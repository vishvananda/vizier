//! Rederive a chosen return's library request from its public retained choices.
//! The typed program reads the chosen land's public pre-move snapshot;
//! the permitted library request retains the successful-return outcome.
//! Dry proposals are never submitted or applied.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game::resolution_evaluation) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::super::context::Context::load(engine.rules_query(), object).ok()?;
    let mut evaluation = context.new_evaluation(engine.rules_query()).ok()?;
    let (program, report) = engine.pack.verified_program(evaluation.program)?;
    vizier_content_magic::land_entry_return::decode(program)??;
    Some((|| {
        if chooser != Some(context.controller()) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let mut available = report.worst_case_work;
        for _ in 0..128 {
            retain_return_outcome(engine, program, &mut evaluation)?;
            let work = evaluation
                .continuation
                .next_operation_work(engine.pack.ruleset(), program)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
            if work == 0 {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            available = available
                .checked_sub(work)
                .ok_or(EngineFault::ProgramEvaluation)?;
            let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
            if chunk.fizzled || chunk.complete {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            if let Some(requests) =
                super::super::request::evaluated_requests(&chunk.effects, context.controller())
            {
                if requests.len() != 1
                    || !matches!(requests.front(), Some(EvaluationRequest::Scry(_)))
                {
                    return Err(EngineFault::InvalidInFlightCursor);
                }
                evaluation.requests = requests;
                super::super::request::validate(engine, &evaluation)?;
                return Ok(evaluation);
            }
        }
        Err(EngineFault::InvalidInFlightCursor)
    })())
}

// The move's target is dead after its proposal commits. A dry reconstruction
// correctly refuses to produce that now-retired target; all later operands,
// history, branch/iteration state, work and pending requests must still agree.
pub(in crate::game::resolution_evaluation) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    let Some((program, _)) = engine.pack.verified_program(left.program) else {
        return false;
    };
    if !matches!(
        vizier_content_magic::land_entry_return::decode(program),
        Some(Some(_))
    ) || left.program != right.program
        || !matches!(left.requests.front(), Some(EvaluationRequest::Scry(_)))
    {
        return false;
    }
    let canonical = |value: &ProgramEvaluation| {
        let mut value = value.clone();
        // The canonical owner's move target and current-incarnation query are
        // dead at the library request. Its successful-return boolean is live.
        for index in [6_u16, 13] {
            if let Some(slot) = value
                .continuation
                .registers
                .values
                .get_mut(usize::from(index))
            {
                *slot = None;
            }
            value.continuation.state.invalid_registers.remove(&index);
        }
        value
    };
    canonical(left) == canonical(right)
}

// A permitted pending surveil is the public proof that this return succeeded.
// Rebuilding a recipient hypothesis must not identify the new incarnation in
// somebody else's hidden hand. Retain that outcome, not a hidden object ID;
// the chosen land's public pre-move snapshot still decides "another Desert".
fn retain_return_outcome(
    engine: &MagicEngine,
    program: &vizier_rules::Program,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let [frame] = evaluation.continuation.cursor.frames.as_mut_slice() else {
        return Ok(());
    };
    if evaluation.continuation.cursor.root_next != 2 || frame.next != 10 {
        return Ok(());
    }
    let vizier_rules::Operation::ForEach { operations, .. } = &program.operations[1] else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let skipped_work = operations[10..12]
        .iter()
        .try_fold(0_u64, |total, op| {
            total.checked_add(
                crate::game::evaluator::operation_work(engine.pack.ruleset(), op).ok()?,
            )
        })
        .ok_or(EngineFault::ProgramEvaluation)?;
    evaluation.continuation.state.remaining_work = evaluation
        .continuation
        .state
        .remaining_work
        .checked_sub(skipped_work)
        .ok_or(EngineFault::ProgramEvaluation)?;
    evaluation.continuation.registers.values.resize(15, None);
    evaluation.continuation.registers.values[14] = Some(crate::state::EvaluationValue::Bool(true));
    frame.next = 12;
    Ok(())
}
