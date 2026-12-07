//! Collect the choices for one public counter bag before staging any mutations.
use std::ops::Bound::{Excluded, Unbounded};

use vizier_content_magic::counter_adjustment::{CHOOSER, RECIPIENT, is_program};
use vizier_core::ObjectId;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CounterAdjustmentInstruction, CounterBag, CounterKindId, DecisionValue,
    EvaluationRequest, EvaluationValue, ObjectRole, ProgramEvaluation, TargetRef,
};

const OPTIONS: [DecisionValue; 2] = [DecisionValue::Bool(false), DecisionValue::Bool(true)];

fn inventory(engine: &MagicEngine, target: ObjectId) -> Option<&CounterBag> {
    let object = engine.rules_query().object(target)?;
    matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        .then_some(&object.counters)
}

pub(in crate::game) fn current_kind(cursor: &InFlightAction) -> Option<CounterKindId> {
    let EvaluationRequest::AdjustExistingCounters(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    request.current_kind
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &CounterAdjustmentInstruction,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(invalid)?;
    let cursor = &evaluation.continuation.cursor;
    let registers = &evaluation.continuation.registers.values;
    let counters = inventory(engine, request.target).ok_or(invalid)?;
    if !is_program(program)
        || evaluation.requests.len() != 1
        || cursor.root_next != 2
        || !cursor.frames.is_empty()
        || request.maximum != MAXIMUM_BOUNDED_ITEMS
        || counters.len() > usize::from(request.maximum)
        || request.add.len() >= usize::from(request.maximum)
        || (request.current_kind.is_none() && !request.add.is_empty())
        || engine.decision_authority(request.player).is_none()
        || registers.get(usize::from(RECIPIENT.index))
            != Some(&Some(EvaluationValue::Target(TargetRef::Object(
                request.target,
            ))))
        || registers.get(usize::from(CHOOSER.index))
            != Some(&Some(EvaluationValue::Player(request.player)))
    {
        return Err(invalid);
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &CounterAdjustmentInstruction,
) -> Result<(), EngineFault> {
    let expected = inventory(engine, request.target)
        .and_then(|bag| bag.keys().nth(request.add.len()))
        .copied();
    if expected.is_none()
        || expected != request.current_kind
        || cursor.decision_player != request.player
        || !matches!(&cursor.stage, InFlightStage::ValueChoice { candidates } if candidates == &OPTIONS)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<super::Step, EngineFault> {
    let Some(EvaluationRequest::AdjustExistingCounters(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let decision = inventory(view, request.target).and_then(|bag| {
        let kind = request
            .current_kind
            .or_else(|| bag.first_key_value().map(|(&kind, _)| kind))?;
        if !bag.contains_key(&kind) {
            return None;
        }
        request.current_kind = Some(kind);
        Some((
            request.player,
            InFlightStage::ValueChoice {
                candidates: OPTIONS.to_vec(),
            },
        ))
    });
    if decision.is_none() {
        evaluation.requests.pop_front();
    }
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(super::Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    mut evaluation: ProgramEvaluation,
    selected: DecisionValue,
) -> MagicOutcome {
    let DecisionValue::Bool(add) = selected else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let Some(EvaluationRequest::AdjustExistingCounters(request)) = evaluation.requests.front_mut()
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(kind) = request.current_kind else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let Some(counters) = inventory(engine, request.target) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    request.add.push(add);
    let object = cursor.subject.object();
    let mut prefix = super::resolution_prefix(engine, object);
    if let Some((&next, _)) = counters.range((Excluded(kind), Unbounded)).next() {
        request.current_kind = Some(next);
    } else {
        if request.add.len() != counters.len() {
            return faulted(EngineFault::InvalidInFlightChoices);
        }
        let target = TargetRef::Object(request.target);
        let changes = counters
            .keys()
            .copied()
            .zip(&request.add)
            .map(|(kind, add)| Ok((&target, kind, if *add { 1 } else { -1 })));
        if let Err(error) = crate::game::source_counter::plan_target_batch(
            engine.rules_query(),
            changes,
            &mut prefix.before,
        ) {
            return faulted(error);
        }
        evaluation.requests.pop_front();
    }
    engine.in_flight = Some(cursor.clone());
    super::run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: vizier_core::PlayerId,
    progress: &crate::SemanticCounterAdjustmentProgress,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::request_prefix::rebuild_counter_adjustment(engine, object, player)?;
    let Some(EvaluationRequest::AdjustExistingCounters(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let current = inventory(engine, request.target)
        .and_then(|bag| bag.keys().nth(progress.add.len()))
        .copied();
    if current != Some(progress.current_kind) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    request.current_kind = current;
    request.add.clone_from(&progress.add);
    Ok(evaluation)
}
