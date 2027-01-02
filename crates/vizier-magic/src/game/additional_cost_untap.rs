//! Counted untap costs may reserve creatures that will tap for mana first.
use std::collections::BTreeSet;

use vizier_content_magic::{AdditionalCostDefinition, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

use super::super::{MagicEngine, ManaAbilityActivation, in_flight::InFlightSubject, web_slinging};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, StackChoices, ZoneKind};

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.rules_query().object(object).is_some_and(
        |state| matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped),
    )
}

fn tap_sources(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> BTreeSet<ObjectId> {
    engine
        .available_mana_abilities_for_subject(player, subject)
        .into_iter()
        .filter(|activation| web_slinging::taps_for_return(engine, *activation))
        .map(|activation| activation.source)
        .collect()
}

fn eligible(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &TargetPredicate,
    object: ObjectId,
) -> bool {
    // {Q} untaps the source and {T} taps it, so a source that pays either
    // symbol does not also pay one of the separate untaps.
    let source_pays_symbol = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.activation.as_ref())
        .is_some_and(|cost| cost.source_symbol_tap_state().is_some());
    (!source_pays_symbol || subject.object_opt() != Some(object))
        && !engine.selected_mana_activation_disposes(object)
        && engine.controlled_cost_object_matches(player, subject, predicate, object)
        && super::super::forbidden_change::can_untap(engine.rules_query(), object)
}

pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &TargetPredicate,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let sources = tap_sources(engine, player, subject);
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            !choices
                .ordered_objects
                .contains(&ObjectReference::Live(*object))
                && (tapped(engine, *object) || sources.contains(object))
                && eligible(engine, player, subject, predicate, *object)
        })
        .collect()
}

pub(super) fn can_reserve(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    count: u16,
    predicate: &TargetPredicate,
    objects: &[ObjectReference],
) -> bool {
    if objects.len() != usize::from(count) {
        return false;
    }
    let mut sources = None;
    objects.iter().enumerate().all(|(index, reference)| {
        let ObjectReference::Live(object) = reference else {
            return false;
        };
        !objects[..index].contains(reference)
            && eligible(engine, player, subject, predicate, *object)
            && (tapped(engine, *object)
                || sources
                    .get_or_insert_with(|| tap_sources(engine, player, subject))
                    .contains(object))
    })
}

/// The already-chosen helpers that still need to tap during the mana prefix.
pub(in crate::game) fn pending_taps(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<Vec<ObjectId>> {
    let ability = engine.ability_for_subject(subject)?;
    let [AdditionalCostDefinition::UntapPermanentCount { .. }] =
        ability.additional_costs.as_slice()
    else {
        return None;
    };
    let sources = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .map_or(&[][..], |cursor| cursor.activated_mana_abilities.as_slice());
    Some(missing_taps(engine, &choices.ordered_objects, sources))
}

fn missing_taps(
    engine: &MagicEngine,
    objects: &[ObjectReference],
    sources: &[ManaAbilityActivation],
) -> Vec<ObjectId> {
    objects
        .iter()
        .filter_map(|reference| {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            (!tapped(engine, *object)
                && !sources.iter().any(|activation| {
                    activation.source == *object
                        && web_slinging::taps_for_return(engine, *activation)
                }))
            .then_some(*object)
        })
        .collect()
}

pub(in crate::game) fn pending_waits_for_mana(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(&cursor.stage, super::super::in_flight::InFlightStage::Payment(choices)
            if pending_taps(engine, cursor.subject, choices).is_some_and(|sources| !sources.is_empty()))
    })
}

pub(super) fn append(
    engine: &MagicEngine,
    objects: &[ObjectReference],
    preceding_mutations: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        mutations.push(super::super::trigger_tapped::state_mutation(
            engine.rules_query(),
            *object,
            false,
            preceding_mutations,
        )?);
    }
    Some(())
}
