//! Public linked exile records (rules 400.7 and 607.2a). A live entry
//! binds the exact card in exile. Never follow it to the next incarnation.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::AbilityZone;
use vizier_core::PlayerId;
use vizier_rules::{PlayPermissionCards, PlayWindow};

use super::{functions_in, owner_allows, recipient_spent, rows};
use crate::state::{Duration, TypedValue, ZoneKind, exile_record};
use crate::{
    CardPack, MagicView, SemanticCostSource, SemanticObjectReference, SemanticReferenceGraph,
    VisibleActionKind,
};

/// An offer can also be justified by another permission. Check the actor,
/// owner, action and receipt when a shared record is its permission.
pub(crate) fn valid(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    view: Option<&MagicView>,
) -> bool {
    if !pack.reads_exile_record() {
        return true;
    }
    let mut entries = graph
        .battlefield
        .iter()
        .flat_map(|host| {
            host.designations
                .iter()
                .filter(|entry| entry.kind == exile_record::EXILED_WITH_DESIGNATION)
                .map(move |entry| (host, entry))
        })
        .peekable();
    if entries.peek().is_none() {
        return true;
    }
    let exiled = graph
        .zones
        .iter()
        .filter(|zone| {
            graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == ZoneKind::Exile
            })
        })
        .flat_map(|zone| &zone.cards)
        .map(|card| (card.handle, card))
        .collect::<BTreeMap<_, _>>();
    let mut linked = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (host, entry) in entries {
        let TypedValue::Object(SemanticObjectReference::Present(handle)) = &entry.value else {
            return false;
        };
        if entry.duration != Duration::Permanent
            || entry.slot != 0
            || entry.source != SemanticCostSource::Rule(exile_record::EXILED_WITH_RULE)
            || !exiled.contains_key(handle)
            || !seen.insert((host.handle, *handle))
        {
            return false;
        }
        linked.entry(handle.0).or_insert_with(Vec::new).push(host);
    }
    let Some(view) = view else { return true };
    for action in &view.actions {
        let Some(id) = action.source else { continue };
        let Some(holders) = linked.get(&id) else {
            continue;
        };
        let card = exiled[&crate::AnalysisHandle(id)];
        let land = match action.kind {
            VisibleActionKind::CastSpell => false,
            VisibleActionKind::PlayLand => true,
            VisibleActionKind::PlayBackFace => {
                let Some(face) = card
                    .representation
                    .card_definition()
                    .and_then(|definition| pack.cast_back_face(definition))
                else {
                    return false;
                };
                pack.is_land_face(face)
            }
            VisibleActionKind::ActivateAbility
            | VisibleActionKind::ActivateManaAbility
            | VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::TakeSpecialAction
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => continue,
        };
        if action.kind != VisibleActionKind::PlayBackFace
            && card
                .representation
                .card_definition()
                .and_then(|definition| pack.default_face(definition))
                .is_some_and(|face| pack.is_land_face(face.id) != land)
        {
            return false;
        }
        let mut shared = false;
        let mut allowed = false;
        for holder in holders {
            for ability in holder
                .characteristics
                .abilities
                .iter()
                .filter_map(|id| pack.catalog().ability(*id))
                .filter(|ability| functions_in(ability, AbilityZone::Battlefield))
            {
                for (program, row) in rows(pack, ability) {
                    let grant = row.permission;
                    let PlayPermissionCards::ExiledWith(owner) = grant.cards else {
                        continue;
                    };
                    if grant.window != PlayWindow::EachPlayersTurn {
                        // This entry also has a controller-only reader.
                        allowed |= holder.characteristics.controller == Some(view.viewer);
                        continue;
                    }
                    shared = true;
                    allowed |= graph.turn.player.active() == Some(view.viewer)
                        && holder
                            .permanent
                            .as_ref()
                            .is_some_and(|status| !status.phased_out)
                        && owner_allows(owner, view.viewer, Some(card.owner))
                        && (if land { grant.lands() } else { grant.spells() })
                        && !recipient_spent(graph, view.viewer, holder.handle, ability.id, program);
                }
            }
        }
        if shared
            && !allowed
            && !other_permission(
                graph,
                pack,
                view.viewer,
                card.handle,
                card.owner,
                card.representation.card_definition(),
            )
        {
            return false;
        }
    }
    true
}

fn other_permission(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    player: PlayerId,
    handle: crate::AnalysisHandle,
    owner: PlayerId,
    definition: Option<vizier_content_magic::CardDefId>,
) -> bool {
    if owner == player
        && super::recipient_allows(
            graph,
            pack,
            player,
            definition,
            vizier_rules::PlayZone::Exile,
            false,
            false,
            None,
        )
    {
        return true;
    }
    graph.effects.iter().any(|effect| {
        effect.controller == Some(player)
            && matches!(&effect.kind, crate::state::EffectKind::Query(rule)
                if rule.query == crate::game::play_grant::PLAY_GRANTED_CARD)
            && matches!(effect.captured.first(),
                Some(TypedValue::Object(SemanticObjectReference::Present(card))) if *card == handle)
    })
}
