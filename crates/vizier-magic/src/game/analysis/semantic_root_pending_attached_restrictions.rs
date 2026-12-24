//! Restore only an unpaid prefix authorized by the current static ability.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{pending_meta, record_pending_command};
use crate::game::attached_restriction_ignore;
use crate::game::in_flight::InFlightStage;
use crate::{
    AbilityActivation, AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome,
    SemanticObjectChoiceOrigin, SemanticPendingObjectChoice, SemanticPendingSubject,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let (source, ability_ordinal) = match choice.subject {
        SemanticPendingSubject::ActivatedAbility {
            source,
            ability_ordinal,
        } => (source, ability_ordinal),
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return Err(Error::InvalidObservation),
    };
    if choice.origin != SemanticObjectChoiceOrigin::Direct
        || !players.contains(&choice.command_player)
        || choice.command_player != choice.decision_player
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !graph.battlefield.iter().any(|row| row.handle == source)
        || !choice.retained_candidates.is_empty()
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || choice.candidates.is_empty()
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.chosen.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
        || engine.in_flight.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let bind = |handles: &[AnalysisHandle]| {
        handles
            .iter()
            .map(|handle| {
                bindings
                    .get(handle)
                    .copied()
                    .ok_or(Error::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let candidates = bind(&choice.candidates)?;
    let chosen = bind(&choice.chosen)?;
    let activation = AbilityActivation {
        source: *bindings.get(&source).ok_or(Error::InvalidObservation)?,
        ability_ordinal,
    };
    let meta = pending_meta(engine, choice.command_player);
    let cursor = attached_restriction_ignore::cursor_for_prefix(engine, meta, activation, &chosen)
        .map_err(|_| Error::InvalidObservation)?;
    let InFlightStage::ObjectChoice {
        candidates: expected,
        ..
    } = &cursor.stage
    else {
        return Err(Error::InvalidObservation);
    };
    if !crate::game::object_choice::same_candidate_set(expected, &candidates) {
        return Err(Error::InvalidObservation);
    }
    // A permitted source and candidate list alone do not authorize an action:
    // let production check priority, controller and the exact ability ordinal.
    let before = engine.state.clone();
    let command = MagicCommand::ActivateAbility { activation };
    let outcome = engine.execute(meta, &command);
    if !matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)) || engine.state != before {
        return Err(Error::InvalidObservation);
    }
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_choice_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending_command(
        engine,
        meta,
        command,
        MagicOutcome::SuspendedObjectChoice(pending),
    );
    Ok(())
}
