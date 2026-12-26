//! A loop that only reads, such as the count of the players who pass a test,
//! in front of a pending choice. A rebuild runs it to its end.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::ObjectId;
use vizier_rules::Operation;

pub(super) fn is(operation: &Operation) -> bool {
    matches!(operation, Operation::ForEach { .. })
        && vizier_rules::choice_prefix::reads_only(operation)
}

/// Run the open loop to its end, one instruction at a time. Each instruction
/// takes work from `available`, which bounds the run.
pub(super) fn finish(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    available: &mut u64,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    while !evaluation.continuation.cursor.frames.is_empty() {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        *available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, evaluation, work)?;
        if chunk.fizzled || chunk.complete || !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(())
}
