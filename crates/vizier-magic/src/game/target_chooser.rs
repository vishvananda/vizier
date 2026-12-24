//! The one player that an ability names to choose a target (rule 603.3d).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, TargetChooser};
use vizier_core::PlayerId;

use super::MagicEngine;
use super::in_flight::InFlightSubject;
use super::query::TargetObservation;
use crate::state::ObjectRole;

/// The player that `chooser` names for the ability on the stack, or none
/// where it names none. The player and the object of the event are those
/// that the ability stored, and an object that left is read as it last was
/// (rule 608.2h).
pub(super) fn named(
    engine: &MagicEngine,
    subject: InFlightSubject,
    ability: &AbilityDefinition,
    chooser: TargetChooser,
) -> Option<PlayerId> {
    let query = engine.rules_query();
    let ObjectRole::StackAbility(stack) = &query.resolution_object(subject.object())?.role else {
        return None;
    };
    let observation = TargetObservation::for_ability(
        ability,
        &stack.captured,
        engine.active_flow().combat.as_ref(),
    );
    match chooser {
        TargetChooser::EventPlayer => observation.event_player(),
        TargetChooser::EventObjectController => {
            super::trigger_reference::reference_controller(query, &observation.event_object()?)
        }
        TargetChooser::DefendingPlayer => {
            super::player_relations::defending_player(query, &stack.source)
        }
        TargetChooser::AbilityController
        | TargetChooser::AbilityControllerForEachOpponent
        | TargetChooser::AbilityControllerForEachPlayer
        | TargetChooser::OpponentChosenByAbilityController => None,
    }
}
