//! Reconstruct only the live suffix after an authenticated controller-mill prefix.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::decode_entry_mill(program).is_ok_and(|(_, recovery)| recovery)
        || chooser != Some(context.controller())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    // The decoder proves that all mill temporaries are dead at this boundary.
    // Its sole live parameter is the public controller of the resolving ability.
    // No historical or current hidden library positions are queried or replayed.
    evaluation.continuation.cursor.root_next = 5;
    let suffix_work = program.operations[5..]
        .iter()
        .try_fold(0_u64, |total, operation| {
            total.checked_add(
                crate::game::evaluator::operation_work(engine.pack.ruleset(), operation).ok()?,
            )
        })
        .ok_or(EngineFault::ProgramEvaluation)?;
    evaluation.continuation.state.remaining_work = suffix_work;
    for _ in 5..9 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if let Some(requests) =
            super::super::request::evaluated_requests(&chunk.effects, context.controller())
        {
            if !matches!(requests.front(), Some(EvaluationRequest::RegionCardMove(_)))
                || requests.len() != 1
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests = requests;
            super::super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

/// A completed mill's dead temporaries and unused prefix work do not belong to
/// the pending decision. Compare the live suffix while retaining native credit.
pub(in crate::game) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    if left == right {
        return true;
    }
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    if !vizier_content_magic::decode_entry_mill(program).is_ok_and(|(_, recovery)| recovery)
        || left.program != right.program
        || left.continuation.cursor.root_next != 9
        || right.continuation.cursor.root_next != 9
        || !matches!(
            left.requests.front(),
            Some(EvaluationRequest::RegionCardMove(_))
        )
    {
        return false;
    }
    let required =
        crate::game::evaluator::operation_work(engine.pack.ruleset(), &program.operations[9]);
    let Ok(required) = required else {
        return false;
    };
    if left.continuation.state.remaining_work < required
        || right.continuation.state.remaining_work < required
    {
        return false;
    }
    if left.continuation.registers.values.len() != 10
        || right.continuation.registers.values.len() != 10
    {
        return false;
    }
    let canonical = |value: &ProgramEvaluation| {
        let mut value = value.clone();
        for register in 1..7 {
            value.continuation.registers.values[register] = None;
        }
        value.continuation.state.remaining_work = required;
        value
    };
    canonical(left) == canonical(right)
}
