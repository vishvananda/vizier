//! Recover a pending discard after an observed draw without drawing again.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Operation, Program};

fn count(program: &Program) -> Option<i64> {
    let Operation::If {
        then_operations, ..
    } = program.operations.get(6)?
    else {
        return None;
    };
    let Operation::ConstInt { value, .. } = then_operations.first()? else {
        return None;
    };
    (*value > 0 && *program == vizier_content_magic::converge_entry_draw_program::program(*value))
        .then_some(*value)
}

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    let discard = count(program)?;
    Some(rebuild(
        engine,
        object,
        chooser.unwrap_or(context.controller()),
        discard,
    ))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    discard: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    if !query.is_resolving_object(object) || context.controller() != chooser {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let program = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?
        .0;
    for _ in 0..16 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(requests) = super::request::evaluated_requests(&chunk.effects, chooser) {
            if matches!(requests.front(), Some(EvaluationRequest::Draw(request))
                if requests.len() == 1 && request.player == chooser && request.count > 0)
            {
                // This pending discard proves the guard observed at least one
                // draw. Its old counter is dead after the branch, so use the
                // canonical witness one below the public current draw count.
                let Some(EvaluationValue::Int(current)) =
                    evaluation.continuation.registers.values[3]
                else {
                    return Err(EngineFault::InvalidInFlightCursor);
                };
                if current <= 0 {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                evaluation.continuation.registers.values[3] =
                    Some(EvaluationValue::Int(current - 1));
                continue;
            }
            if !matches!(requests.front(), Some(EvaluationRequest::Discard(request))
                if requests.len() == 1 && request.player == chooser && request.chooser == chooser && request.count == discard)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

pub(super) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    if left.program != right.program
        || engine
            .pack
            .verified_program(left.program)
            .and_then(|(program, _)| count(program))
            .is_none()
    {
        return false;
    }
    let normalize = |value: &ProgramEvaluation| {
        let mut value = value.clone();
        if value.continuation.registers.values.len() != 7
            || !matches!(value.requests.front(), Some(EvaluationRequest::Discard(_)))
        {
            return None;
        }
        let Some(EvaluationValue::Int(before)) = value.continuation.registers.values[3] else {
            return None;
        };
        let Some(EvaluationValue::Int(after)) = value.continuation.registers.values[4] else {
            return None;
        };
        if before < 0 || before >= after {
            return None;
        }
        value.continuation.registers.values[3] = None;
        Some(value)
    };
    normalize(left)
        .zip(normalize(right))
        .is_some_and(|(left, right)| left == right)
}
