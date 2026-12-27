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
    // The zone of the face-down object, and whether it is a spell there.
    let (zone, spell) = match &object.role {
        ObjectRole::Permanent(_) => (ZoneKind::Battlefield, false),
        ObjectRole::Spell(_) => (ZoneKind::Stack, true),
        ObjectRole::ZoneCard
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    object.location == engine.location(zone, None)
        && card.copy.is_none()
        && card.face.face_down.is_some_and(|rule| {
            // A face-down spell has no ability of its own rule.
            let fixed = !spell
                && [
                    crate::game::morph::DISGUISE_FACE_DOWN,
                    crate::game::cloak::CLOAK_FACE_DOWN,
                ]
                .contains(&rule)
                && engine
                    .characteristic_rules
                    .face_down_values(rule)
                    .is_some_and(|values| values.abilities.contains(&ability.definition));
            fixed || given_by_another(engine, card, ability)
        })
}

/// Whether another card gave the ability. A face-down permanent shows none of
/// its own (rule 708.2), so every player saw the effect that gave this one.
/// Work: one pass over the faces of one card.
fn given_by_another(
    engine: &MagicEngine,
    card: &crate::state::CardLikeRepresentation,
    ability: &StackAbilityState,
) -> bool {
    let catalog = engine.pack.catalog();
    let Some(own) = card.card_definition() else {
        return false;
    };
    catalog
        .ability(ability.definition)
        .is_some_and(|definition| match definition.owner {
            vizier_content_magic::AbilityOwner::Face(face) => {
                catalog.face(face).is_some_and(|face| face.card != own)
            }
            vizier_content_magic::AbilityOwner::Token(_) => true,
        })
}
