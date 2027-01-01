//! An activation can read the result of one random discard (rules 400.7,
//! 602.2b, 608.2h and 701.9). Only the new public incarnation supplies
//! characteristics. The random selection transcript remains private.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use super::RandomDiscardInstruction;
use crate::game::query::RulesQuery;
use crate::state::{
    CommittedEvent, DiscardCause, MagicEventKind, ObjectReference, ObjectRole, ResolutionMutation,
    StackAbilityKind, VisibilityPolicy, VisibilityScope, ZoneKind, ZoneMoveReason,
};
use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition, DefinitionCatalog};
use vizier_core::PlayerId;

/// A singleton random payment has no announced object. The set parameter
/// reads its public result, which can be empty after replacement.
pub(in crate::game) fn reads_result(
    catalog: &DefinitionCatalog,
    definition: &AbilityDefinition,
) -> bool {
    matches!(
        definition.additional_costs.as_slice(),
        [AdditionalCostDefinition::DiscardRandomCards(1)]
    ) && definition
        .activation
        .as_ref()
        .is_some_and(|cost| !cost.is_mana_ability)
        && definition.mode_choice.is_none()
        && definition.resolution_object_choice.is_none()
        && definition
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                program
                    .parameters
                    .iter()
                    .filter(|input| input.value_type == vizier_rules::ValueType::ObjectSet)
                    .count()
                    == 1
            })
}

/// A public graveyard or replacement destination can supply the result even
/// after that incarnation leaves play. Never resolve a private hand snapshot.
pub(in crate::game) fn public_card(
    query: RulesQuery<'_>,
    player: PlayerId,
    reference: &ObjectReference,
) -> bool {
    let Some(card) = query.reference_object(reference) else {
        return false;
    };
    if query.reference_owner(reference) != Some(player)
        || card.location.container.is_some()
        || card
            .representation
            .card_like()
            .is_none_or(|value| value.face.face_down.is_some())
    {
        return false;
    }
    let Some(region) = query.active_game().regions.get(card.location.region) else {
        return false;
    };
    let destination = match region.kind {
        ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Battlefield => true,
        ZoneKind::Library
        | ZoneKind::Hand
        | ZoneKind::Stack
        | ZoneKind::Command
        | ZoneKind::Ante => false,
    };
    destination
        && region.visibility == VisibilityPolicy::Public
        && match reference {
            ObjectReference::Live(_) => true,
            ObjectReference::LastKnown(id) => query
                .last_known(*id)
                .is_some_and(|snapshot| snapshot.visibility == VisibilityScope::Public),
        }
}

/// Bind only the actual move in this payment step. A later random cost
/// belongs to the outer activation, so an earlier mana payment cannot fill
/// its input. No draw, command choice or second random selection is needed.
pub(in crate::game) fn record(
    query: RulesQuery<'_>,
    instruction: &RandomDiscardInstruction,
    events: &[CommittedEvent],
    pending: &mut VecDeque<ResolutionMutation>,
) {
    let Some(card) = performed_card(query, instruction.player, events) else {
        return;
    };
    for mutation in pending {
        if let ResolutionMutation::RandomDiscard(next) = mutation
            && next.cause == DiscardCause::Cost
        {
            return;
        }
        let ResolutionMutation::Events(creations) = mutation else {
            continue;
        };
        for creation in creations {
            let MagicEventKind::ObjectCreated { object, .. } = creation else {
                continue;
            };
            let ObjectRole::StackAbility(ability) = &mut object.role else {
                continue;
            };
            if ability.kind != StackAbilityKind::Activated
                || ability.is_copy
                || ability.controller != instruction.player
                || ability.activation_cost.is_none()
                || !ability.choices.ordered_objects.is_empty()
            {
                continue;
            }
            let catalog = query.pack.catalog();
            if !catalog
                .ability(ability.definition)
                .is_some_and(|definition| reads_result(catalog, definition))
            {
                continue;
            }
            ability.choices.ordered_objects.push(card);
            return;
        }
    }
}

fn performed_card(
    query: RulesQuery<'_>,
    player: PlayerId,
    events: &[CommittedEvent],
) -> Option<ObjectReference> {
    let selected = events.iter().find_map(|event| {
        if let MagicEventKind::RegionRandomSelection(selection) = &event.kind
            && let [selected] = selection.selected.as_slice()
        {
            return Some(*selected);
        }
        None
    })?;
    for event in events {
        let MagicEventKind::ZoneChanged(batch) = &event.kind else {
            continue;
        };
        for transition in &batch.transitions {
            if transition.old_object == selected
                && transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost)
                && let [successor] = transition.successors.as_slice()
            {
                let mut card = ObjectReference::Live(successor.object.id);
                query.resume_information_reference(&mut card)?;
                return public_card(query, player, &card).then_some(card);
            }
        }
    }
    None
}
