//! A face-down rule may disclose its fixed public ability without a printed face.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{ObjectReference, ObjectRole, StackAbilityState, ZoneKind};
use crate::{MagicEngine, SimulationError};

pub(super) fn public_source(
    engine: &MagicEngine,
    viewer: vizier_core::PlayerId,
    ability: &StackAbilityState,
) -> bool {
    let query = engine.rules_query();
    let mut source = ability.source.clone();
    if query.resume_information_reference(&mut source).is_none() {
        return false;
    }
    let object = match source {
        ObjectReference::Live(id) => query.object(id),
        ObjectReference::LastKnown(id) => engine
            .recipient_retained_state(viewer, id)
            .map(|snapshot| &snapshot.object),
    };
    object.is_some_and(|object| valid(engine, object, ability))
}

pub(super) fn validate_source(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<(), SimulationError> {
    let query = engine.rules_query();
    let mut source = ability.source.clone();
    query
        .resume_information_reference(&mut source)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let object = match source {
        ObjectReference::Live(id) => query.object(id),
        ObjectReference::LastKnown(id) => query.last_known(id).map(|snapshot| &snapshot.object),
    }
    .ok_or(SimulationError::IncompleteKnowledge)?;
    if object
        .representation
        .card_like()
        .is_some_and(|card| card.face.face_down.is_some())
        && !valid(engine, object, ability)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    Ok(())
}

fn valid(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    ability: &StackAbilityState,
) -> bool {
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    let permanent = match &object.role {
        ObjectRole::Permanent(_) => true,
        ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    };
    permanent
        && object.location == engine.location(ZoneKind::Battlefield, None)
        && card.face.face_down.is_some_and(|rule| {
            [
                crate::game::morph::DISGUISE_FACE_DOWN,
                crate::game::cloak::CLOAK_FACE_DOWN,
            ]
            .contains(&rule)
        })
        && card.copy.is_none()
        && card
            .face
            .face_down
            .and_then(|rule| engine.characteristic_rules.face_down_values(rule))
            .is_some_and(|values| values.abilities.contains(&ability.definition))
}
