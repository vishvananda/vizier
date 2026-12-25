//! A player who must choose a target leaves while the announcement waits
//! (rules 800.4a and 800.4g). The action goes on: another player is asked
//! and the targets that the controller chose stay.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use super::super::in_flight::{InFlightStage, InFlightSubject, PlayerChoicePurpose};
use super::super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::StackChoices;

pub(super) struct Reask {
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    choices: StackChoices,
    location: crate::state::ObjectLocation,
}

/// The announcement that `leaving` interrupts as a chooser of its targets, or
/// as one of the players that the controller picks the chooser from.
pub(super) fn interrupted(engine: &MagicEngine, leaving: PlayerId) -> Option<Reask> {
    let cursor = engine.in_flight.as_ref()?;
    let trigger = match cursor.subject {
        InFlightSubject::Cast(_) | InFlightSubject::ActivatedAbility(_) => false,
        InFlightSubject::ResolutionAbility(_) => {
            if !engine.is_pending_trigger_target(cursor.subject) {
                return None;
            }
            true
        }
        InFlightSubject::CastBack(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => return None,
    };
    let controller = if trigger {
        engine.controller(cursor.subject.object())?
    } else {
        cursor.meta.player
    };
    if leaving == controller {
        return None;
    }
    let choices = match &cursor.stage {
        InFlightStage::Targets { choices, .. } => {
            (cursor.decision_player == leaving).then_some(choices)?
        }
        InFlightStage::PlayerChoice {
            purpose: PlayerChoicePurpose::TargetChooser(choices),
            ..
        } => choices,
        InFlightStage::PlayerChoice { .. }
        | InFlightStage::ValueChoice { .. }
        | InFlightStage::CoinFlipDecision { .. }
        | InFlightStage::EntryValues(_)
        | InFlightStage::TriggerOrder { .. }
        | InFlightStage::Modes { .. }
        | InFlightStage::Variables { .. }
        | InFlightStage::ObjectChoice { .. }
        | InFlightStage::TapStateChoice { .. }
        | InFlightStage::TextWordChoice { .. }
        | InFlightStage::ManaAbilityChoice { .. }
        | InFlightStage::DamageOrder { .. }
        | InFlightStage::DiscardPlacementChoice { .. }
        | InFlightStage::Payment(_)
        | InFlightStage::ReplacementChoice { .. }
        | InFlightStage::ObjectGroupChoice { .. }
        | InFlightStage::ProliferateChoice { .. }
        | InFlightStage::VentureChoice { .. }
        | InFlightStage::ComponentChoice { .. } => return None,
    };
    // The boundary asks a trigger with no target yet again by itself.
    if trigger && choices.target_groups.is_empty() {
        return None;
    }
    let location = engine
        .state
        .objects()
        .get(cursor.subject.object())?
        .location;
    Some(Reask {
        location,
        meta: cursor.meta,
        subject: cursor.subject,
        choices: choices.clone(),
    })
}

/// Ask again after the departure. `departure` is the outcome of the
/// concession. An action that can no longer be announced is reversed.
pub(super) fn ask_again(
    engine: &mut MagicEngine,
    reask: Reask,
    departure: MagicOutcome,
) -> MagicOutcome {
    // The boundary asks a pending trigger again from the start; that question
    // is replaced by one that keeps the targets already chosen.
    let derived = engine.in_flight.take();
    let other = derived
        .as_ref()
        .is_some_and(|cursor| cursor.subject != reask.subject);
    let remains = engine
        .state
        .objects()
        .get(reask.subject.object())
        .is_some_and(|object| object.location == reask.location);
    if !other && remains {
        let mut meta = derived.as_ref().map_or(reask.meta, |cursor| cursor.meta);
        // The departure moved the revision that the answer is made against.
        meta.base_revision = engine.state.revision;
        let outcome = engine.suspend_for_opponent_target_groups(meta, reask.subject, reask.choices);
        let held = engine.in_flight.as_ref().is_some_and(|cursor| {
            engine
                .validate_target_authority_in_flight(cursor)
                .is_ok_and(|valid| valid)
        });
        if !outcome.refused() && held {
            // A boundary question belongs to the concession. Otherwise the
            // command that announced the action waits for the new answer.
            if derived.is_some() {
                return outcome;
            }
            record(engine, reask.meta, outcome, Some(meta.base_revision));
            return departure;
        }
        engine.in_flight = None;
    }
    engine.in_flight = derived;
    if engine.in_flight.is_none() {
        record(engine, reask.meta, MagicOutcome::DecisionAborted, None);
    }
    departure
}

fn record(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    outcome: MagicOutcome,
    revision: Option<vizier_core::StateRevision>,
) {
    if let Some(stored) = engine.idempotency.get_mut(&(meta.actor, meta.command_id)) {
        stored.outcome = outcome;
        if let Some(revision) = revision {
            stored.meta.base_revision = revision;
        }
    }
}
