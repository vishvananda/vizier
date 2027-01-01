//! Rederive a side-effect-free evaluated source choice from the recipient root.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::{EvaluationRequest, ObjectRole};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingObjectChoice,
    SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::Operation;

pub(in super::super) fn bind_retained_sources(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, crate::state::LastKnownId>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let Some(choice) = &graph.pending_object_choice else {
        return Ok(());
    };
    for (handle, snapshot) in &choice.retained_candidates {
        let retained = snapshots
            .get(snapshot)
            .and_then(|id| engine.state.last_known.get(*id))
            .ok_or(SimulationError::InvalidObservation)?;
        if bindings.insert(*handle, retained.object.id).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let (handle, spell_subject) = match choice.subject {
        SemanticPendingSubject::ResolutionSpell(handle) => (handle, true),
        SemanticPendingSubject::ResolutionAbility(handle) => (handle, false),
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return Err(Error::InvalidObservation),
    };
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.is_empty()
        || choice.candidates.windows(2).any(|pair| pair[0] >= pair[1])
        || !choice.chosen.is_empty()
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || choice.explicit_look
        || !graph
            .stack
            .iter()
            .any(|entry| entry.object == handle && entry.spell.is_some() == spell_subject)
    {
        return Err(Error::InvalidObservation);
    }
    let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    let role = engine
        .state
        .objects()
        .get(object)
        .map(|row| row.role.clone())
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let matching_role = matches!(
        (&choice.subject, &role),
        (
            SemanticPendingSubject::ResolutionSpell(_),
            ObjectRole::Spell(_)
        ) | (
            SemanticPendingSubject::ResolutionAbility(_),
            ObjectRole::StackAbility(_)
        )
    );
    if !matching_role || !engine.rules_query().is_resolving_object(object) {
        return Err(Error::InvalidObservation);
    }
    let evaluation = crate::game::resolution_evaluation::initial_evaluation(engine, object)
        .map_err(|_| Error::InvalidObservation)?;
    let mut seed = InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        object,
        choice.decision_player,
        candidates.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    seed.evaluation = Some(evaluation);
    seed.refresh_hash();
    engine.in_flight = Some(seed);
    let mut outcome = match role {
        ObjectRole::Spell(spell) => engine.resolve_spell(meta, object, &spell),
        ObjectRole::StackAbility(ability) => engine.resolve_stack_ability(meta, object, &ability),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => unreachable!("checked stack role"),
    };
    // A query over many objects yields often. The bound only stops a program
    // that never ends.
    for _ in 0..4096 {
        if !matches!(outcome, MagicOutcome::WorkYield(_)) {
            break;
        }
        outcome = engine
            .resume_work_untracked()
            .ok_or(Error::InvalidObservation)?
            .1;
    }
    let pending = match outcome {
        MagicOutcome::SuspendedObjectChoice(pending) => pending,
        MagicOutcome::Committed(_) => engine
            .pending_object_choice_decision()
            .ok_or(Error::InvalidObservation)?,
        MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::Rejected(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::Faulted(_) => return Err(Error::InvalidObservation),
    };
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(Error::InvalidObservation)?;
    if cursor.subject != InFlightSubject::ResolutionAbility(object)
        || cursor.decision_player != choice.decision_player
        || !matches!(&cursor.stage, InFlightStage::ObjectChoice { candidates: actual, chosen }
            if *actual == candidates && chosen.is_empty())
        || evaluation.requests.len() != 1
        || !matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::SourceChoice(_))
        )
        || !super::super::super::evaluation_prefix::replayable_prefix(
            engine,
            evaluation,
            |operation| matches!(operation, Operation::ApplyAction { .. }),
        )
    {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending_command(
        engine,
        meta,
        MagicCommand::PassPriority,
        MagicOutcome::SuspendedObjectChoice(pending),
    );
    Ok(())
}
