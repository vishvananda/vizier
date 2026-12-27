use vizier_content_magic::TargetPredicate;

use super::super::in_flight::InFlightSubject;
use super::AdditionalCostPlan;
use super::{MagicEngine, ObjectReference, PlayerId, StackChoices, ZoneKind, ZoneMoveReason};

pub(super) fn choices_satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &TargetPredicate,
    static_count: usize,
    choices: &StackChoices,
) -> bool {
    let Some(dynamic_count) = choices.ordered_objects.len().checked_sub(static_count) else {
        return false;
    };
    choices.ordered_objects[..dynamic_count]
        .iter()
        .enumerate()
        .all(|(index, reference)| {
            matches!(reference, ObjectReference::Live(object)
                if engine.sacrifice_cost_object_matches(player, subject, predicate, *object)
                    && !engine.selected_mana_activation_disposes(*object)
                    && !choices.ordered_objects[..index].contains(reference))
        })
        && engine.static_sacrifices_match(
            player,
            subject,
            &choices.ordered_objects[..dynamic_count],
            &choices.ordered_objects[dynamic_count..],
        )
}

pub(super) fn pending_objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &TargetPredicate,
    choices: &StackChoices,
) -> Vec<vizier_core::ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.sacrifice_cost_object_matches(player, subject, predicate, *object)
                && !engine.selected_mana_activation_disposes(*object)
                && !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
        })
        .collect()
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &TargetPredicate,
    static_count: usize,
    choices: &StackChoices,
    preceding_zone_changes: usize,
) -> Option<AdditionalCostPlan> {
    let dynamic_count = choices.ordered_objects.len().checked_sub(static_count)?;
    let mut zone_change_batches = Vec::new();
    let mut locked_choices = choices.clone();
    for (index, reference) in choices.ordered_objects[..dynamic_count].iter().enumerate() {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        if !engine.sacrifice_cost_object_matches(player, subject, predicate, *object)
            || engine.selected_mana_activation_disposes(*object)
        {
            return None;
        }
        let owner = engine.owner(*object)?;
        zone_change_batches.push(vec![
            engine
                .additional_cost_move(*object, owner)
                .with_reason(ZoneMoveReason::Sacrifice),
        ]);
        let lki_index = engine
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?
            .checked_add(index)?;
        locked_choices.ordered_objects[index] = ObjectReference::LastKnown(
            super::LastKnownId::from_index(u32::try_from(lki_index).ok()?),
        );
    }
    super::lock::merge_from(&mut zone_change_batches, 0);
    engine.append_static_sacrifice_costs(
        choices,
        dynamic_count,
        preceding_zone_changes,
        &mut zone_change_batches,
        &mut locked_choices,
    )?;
    Some(AdditionalCostPlan {
        mutations: Vec::new(),
        zone_change_batches,
        random_discards: Vec::new(),
        locked_choices,
    })
}
