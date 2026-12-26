//! The one player that an ability names to choose a target (rule 603.3d).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, TargetChooser};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use super::in_flight::{InFlightStage, InFlightSubject};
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
        | TargetChooser::OpponentChosenByAbilityController
        | TargetChooser::Random
        | TargetChooser::ControllerOfFirstTarget => None,
    }
}

/// The player who controls the object that the announcement already holds for
/// its first target. There is none before that target is chosen.
pub(super) fn of_first_target(
    engine: &MagicEngine,
    choices: &crate::state::StackChoices,
) -> Option<PlayerId> {
    let first = choices
        .target_groups
        .iter()
        .find(|group| group.restriction.0 == 1)?;
    match first.targets.first()? {
        crate::state::TargetRef::Object(object) => engine.rules_query().controller(*object),
        crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => None,
    }
}

/// The spell that another player chooses a target for. A spell moves to the
/// stack before its targets are chosen (rule 601.2a), so that player sees it.
pub(super) fn shown_card(engine: &MagicEngine, viewer: PlayerId) -> Option<ObjectId> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightSubject::Cast(object) = cursor.subject else {
        return None;
    };
    (matches!(cursor.stage, InFlightStage::Targets { .. })
        && cursor.decision_player != cursor.meta.player
        && engine.decision_authority(cursor.decision_player) == Some(viewer))
    .then_some(object)
}
