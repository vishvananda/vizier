//! Chosen discard costs consume distinct cards from the payer's hand.
use super::{
    AdditionalCostDefinition, MagicEngine, ObjectId, ObjectReference, PlayerId, StackChoices,
    ZoneKind,
};
use crate::game::in_flight::InFlightSubject;

pub(super) fn is_group(costs: &[AdditionalCostDefinition]) -> bool {
    !costs.is_empty()
        && costs
            .iter()
            .all(|cost| *cost == AdditionalCostDefinition::DiscardChosenCard)
}
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    count: usize,
    choices: &StackChoices,
) -> bool {
    choices.ordered_objects.len() == count
        && choices
            .ordered_objects
            .iter()
            .enumerate()
            .all(|(index, reference)| {
                matches!(reference, ObjectReference::Live(object)
                    if eligible(engine, player, subject, *object)
                        && !choices.ordered_objects[..index].contains(reference))
            })
}

pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .filter(|object| {
            can_select(subject, *object)
                && super::composite::departing_source(engine, subject) != Some(*object)
                && !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
        })
        .collect()
}

pub(super) fn eligible(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    object: ObjectId,
) -> bool {
    can_select(subject, object)
        && super::composite::departing_source(engine, subject) != Some(object)
        && engine
            .state
            .active_object(object)
            .is_some_and(|card| card.location == engine.location(ZoneKind::Hand, Some(player)))
}

fn can_select(subject: InFlightSubject, object: ObjectId) -> bool {
    // The cast remains in its old zone until the payment commits.
    !matches!(subject, InFlightSubject::Cast(spell) | InFlightSubject::CastBack(spell) if spell == object)
}
