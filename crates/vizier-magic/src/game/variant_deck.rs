//! Schemes and the scheme deck (rules 314 and 904). A deck is a hidden region
//! of the command zone. A face-up card is a card object in the shared command
//! region, where its abilities function (rule 904.8). Work is linear in the
//! objects of the shared command region, which holds commanders and emblems.

use super::EngineFault;
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use crate::state::{
    MagicState, ObjectLocation, ObjectReference, ObjectRole, ObjectState, PendingTriggerOrigin,
    RegionPlacement, RegionScope, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{CardDefId, Layout};
use vizier_core::{ObjectId, PlayerId};

/// The definition of `object` when it is a scheme card.
fn scheme(pack: &crate::CardPack, object: &ObjectState) -> Option<CardDefId> {
    let definition = object.representation.card_like()?.card_definition()?;
    (pack.catalog().card(definition)?.layout == Layout::Scheme).then_some(definition)
}

/// The face-up scheme cards, in zone order.
pub(in crate::game) fn face_up(query: RulesQuery<'_>) -> impl Iterator<Item = ObjectId> + '_ {
    query
        .optional_location(ZoneKind::Command, None)
        .into_iter()
        .flat_map(move |location| query.objects_in(location))
        .copied()
        .filter(move |id| {
            query.object(*id).is_some_and(|object| {
                matches!(object.role, ObjectRole::ZoneCard) && scheme(query.pack, object).is_some()
            })
        })
}

/// The controller and the ability definition of a source in the command zone
/// that is no commander: an emblem or a face-up scheme (rules 114.4 and
/// 314.5).
pub(in crate::game) fn command_source(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Option<(PlayerId, CardDefId)> {
    let object = query.object(id)?;
    match object.role {
        ObjectRole::Emblem { controller } => Some((
            controller,
            crate::state::emblem::object_template(query.pack, object)?,
        )),
        ObjectRole::ZoneCard => {
            let definition = scheme(query.pack, object)?;
            let region = query.active_game().regions.get(object.location.region)?;
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Shared)
                .then_some(())?;
            Some((query.owner(id)?, definition))
        }
        ObjectRole::Permanent(_)
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_) => None,
    }
}

/// The owner of the deck that the region is.
pub(in crate::game) fn deck_owner(
    state: &MagicState,
    location: ObjectLocation,
) -> Option<PlayerId> {
    let region = super::query::active_game(state)
        .regions
        .get(location.region)?;
    match region.scope {
        RegionScope::Player(player) if region.kind == ZoneKind::Command => Some(player),
        RegionScope::Player(_)
        | RegionScope::Shared
        | RegionScope::Team(_)
        | RegionScope::Flow(_) => None,
    }
}

/// Rule 701.32b: the top card of the deck of `player` moves off the deck and
/// turns face up. A player without a deck, or with an empty one, sets nothing
/// in motion.
pub(in crate::game) fn set_in_motion(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let Some(deck) = query.optional_location(ZoneKind::Command, Some(player)) else {
        return Ok(None);
    };
    let Some(top) = query.objects_in(deck).last() else {
        return Ok(None);
    };
    Ok(Some(ZoneChangeRequest::move_to(
        *top,
        query.address().game,
        query.location(ZoneKind::Command, None),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )))
}

/// Whether the scheme is not ongoing (rule 314.6).
fn leaves_alone(query: RulesQuery<'_>, id: ObjectId) -> bool {
    let ongoing = query.pack.catalog().registries.supertypes.id_for("Ongoing");
    query
        .object(id)
        .and_then(|object| scheme(query.pack, object))
        .and_then(|definition| query.pack.default_face(definition))
        .is_some_and(|face| {
            ongoing.is_none_or(|ongoing| !face.type_line.supertypes.contains(&ongoing))
        })
}

/// A move of a face-up scheme to the command zone. Rule 701.33a: only an
/// ongoing scheme is abandoned, and nothing else moves a scheme there. `None`
/// means that the object is no face-up scheme.
pub(in crate::game) fn abandoned(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Result<Option<Option<ZoneChangeRequest>>, EngineFault> {
    let face_up_scheme = command_source(query, id).is_some()
        && query
            .object(id)
            .is_some_and(|object| scheme(query.pack, object).is_some());
    if !face_up_scheme {
        return Ok(None);
    }
    if leaves_alone(query, id) {
        return Ok(Some(None));
    }
    bottom_of_deck(query, id).map(|request| Some(Some(request)))
}

/// Rule 314.7: an ability of a scheme that has triggered and did not leave the
/// stack yet keeps every non-ongoing scheme face up (rule 704.6e).
fn scheme_ability_waits(query: RulesQuery<'_>, waiting: &[ObservedTrigger]) -> bool {
    let is_scheme = |source: &ObjectReference| match source {
        ObjectReference::Live(id) => query
            .object(*id)
            .is_some_and(|object| scheme(query.pack, object).is_some()),
        ObjectReference::LastKnown(_) => false,
    };
    waiting.iter().any(|trigger| is_scheme(&trigger.source))
        || query.active_flow().pending_triggers.iter().any(|trigger| {
            matches!(&trigger.origin, PendingTriggerOrigin::Card { source, .. }
                if is_scheme(source))
        })
        || query
            .objects_in(query.location(ZoneKind::Stack, None))
            .iter()
            .filter_map(|id| query.object(*id))
            .any(|object| {
                matches!(&object.role, ObjectRole::StackAbility(ability)
                    if is_scheme(&ability.source))
            })
}

/// Rule 704.6e: a face-up scheme that is not ongoing goes to the bottom of its
/// owner's deck.
pub(in crate::game) fn state_based_requests(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    waiting: &[ObservedTrigger],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let query = queries.query(state);
    let done = face_up(query)
        .filter(|id| leaves_alone(query, *id))
        .collect::<Vec<_>>();
    if done.is_empty() || scheme_ability_waits(query, waiting) {
        return Ok(Vec::new());
    }
    done.into_iter()
        .map(|id| bottom_of_deck(query, id))
        .collect()
}

/// Turns a face-up scheme face down on the bottom of its owner's deck.
pub(in crate::game) fn bottom_of_deck(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Result<ZoneChangeRequest, EngineFault> {
    let owner = query.owner(id).ok_or(EngineFault::CreatureOwner)?;
    let deck = query
        .optional_location(ZoneKind::Command, Some(owner))
        .ok_or(EngineFault::ZoneChange)?;
    Ok(ZoneChangeRequest::move_to(
        id,
        query.address().game,
        deck,
        RegionPlacement::Bottom,
        ObjectRole::ZoneCard,
    ))
}
