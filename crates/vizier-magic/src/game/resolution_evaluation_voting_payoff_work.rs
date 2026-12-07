//! A finite worst-case budget for only the unexecuted suffix.
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_rules::{Operation, Program};

pub(super) fn bound(
    engine: &MagicEngine,
    program: &Program,
    e: &ProgramEvaluation,
) -> Result<u64, EngineFault> {
    e.continuation.cursor.suffix_work_bound(
        &program.operations,
        |path| {
            crate::game::evaluator::sequence::block_at(&program.operations, path)
                .map_err(|_| EngineFault::InvalidInFlightCursor)
        },
        |ops| block(engine, ops),
        |i| {
            i.values
                .len()
                .checked_sub(i.next as usize)
                .and_then(|n| u64::try_from(n).ok())
                .ok_or(EngineFault::InvalidInFlightCursor)
        },
        || EngineFault::InvalidInFlightCursor,
    )
}
fn block(engine: &MagicEngine, ops: &[Operation]) -> Result<u64, EngineFault> {
    ops.iter().try_fold(0_u64, |total, op| {
        let base = crate::game::evaluator::operation_work(engine.pack.ruleset(), op)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let nested = if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = op
        {
            block(engine, then_operations)?.max(block(engine, else_operations)?)
        } else if let Operation::ForEach {
            maximum,
            operations,
            ..
        } = op
        {
            block(engine, operations)?
                .checked_mul(u64::from(*maximum))
                .ok_or(EngineFault::ProgramEvaluation)?
        } else {
            0
        };
        total
            .checked_add(base)
            .and_then(|v| v.checked_add(nested))
            .ok_or(EngineFault::ProgramEvaluation)
    })
}
