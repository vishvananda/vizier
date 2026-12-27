//! Explicit recipient bindings for sneak's public returned attacker and defender.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use super::analysis::{SemanticObjectReference, SemanticReferenceTarget, SimulationError};
use crate::state::{DefenderRef, MagicCost, ObjectReference, ObjectRole, StackChoices};
use vizier_core::PlayerId;

pub(super) fn export_defender(
    value: Option<&(DefenderRef, PlayerId)>,
    mut reference: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<Option<(SemanticReferenceTarget, PlayerId)>, SimulationError> {
    value
        .map(|(defender, player)| {
            let defender = match defender {
                DefenderRef::Player(player) => SemanticReferenceTarget::Player(*player),
                DefenderRef::Planeswalker(object) => {
                    SemanticReferenceTarget::Object(reference(object)?)
                }
                // Battle admission needs a distinct typed recipient defender; the
                // existing boundary rejects battles before independent-root construction.
                DefenderRef::Battle(_) => return Err(SimulationError::InvalidObservation),
            };
            Ok((defender, *player))
        })
        .transpose()
}

pub(super) fn reconstruct_defender(
    value: Option<&(SemanticReferenceTarget, PlayerId)>,
    mut reference: impl FnMut(&SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
) -> Result<Option<(DefenderRef, PlayerId)>, SimulationError> {
    value
        .map(|(defender, player)| {
            let defender = match defender {
                SemanticReferenceTarget::Player(defender) if defender == player => {
                    DefenderRef::Player(*defender)
                }
                SemanticReferenceTarget::Object(object) => {
                    DefenderRef::Planeswalker(reference(object)?)
                }
                SemanticReferenceTarget::Player(_)
                | SemanticReferenceTarget::Team(_)
                | SemanticReferenceTarget::DepartedAbility => {
                    return Err(SimulationError::InvalidObservation);
                }
            };
            Ok((defender, *player))
        })
        .transpose()
}

pub(super) fn public_selection(
    engine: &MagicEngine,
    object: &crate::state::ObjectState,
    choices: &StackChoices,
) -> bool {
    let ObjectRole::Spell(spell) = &object.role else {
        return false;
    };
    if choices.sneak.is_none()
        || spell.choices != *choices
        || spell.cast_via != crate::state::CastMethod::Alternative(super::sneak::SNEAK_CAST)
        || choices.sneak_defender().is_none()
        || !spell.cost.has_single_additional_object_cost()
    {
        return false;
    }
    let [ObjectReference::LastKnown(id)] = choices.ordered_objects.as_slice() else {
        return false;
    };
    object
        .representation
        .card_like()
        .and_then(|card| engine.pack.catalog().face(card.face.face))
        .is_some_and(|face| face.sneak_cost.is_some())
        && engine.state.last_known.get(*id).is_some_and(|known| {
            known.visibility == crate::state::VisibilityScope::Public
                && matches!(known.object.role, ObjectRole::Permanent(_))
        })
}
