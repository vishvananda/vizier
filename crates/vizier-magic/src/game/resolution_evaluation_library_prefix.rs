//! Output-free committed instructions preceding a library decision.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::{ActionKind, Operation};

pub(super) fn committed(operation: &Operation) -> bool {
    super::super::committed_prefix_operation(operation)
        || matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop | ActionKind::RevealHandDiscardByChooser,
                ..
            }
        )
}

/// Follow the production conditional cursor, never a loop or simultaneous group.
/// Inside a branch, only pure instructions and the terminal library action are
/// replayable. In particular, a historical branch query cannot be recomputed.
pub(super) fn instruction<'a>(
    program: &'a vizier_rules::Program,
    evaluation: &crate::state::ProgramEvaluation,
    conditional: bool,
) -> Result<&'a Operation, crate::game::EngineFault> {
    use crate::game::EngineFault;
    let cursor = &evaluation.continuation.cursor;
    let (operations, index) = if let Some(frame) = cursor.frames.last() {
        if !conditional
            || cursor
                .frames
                .iter()
                .any(|frame| frame.iteration.is_some() || frame.group.is_some())
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        (
            crate::game::evaluator::sequence::block_at(&program.operations, &frame.path)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?,
            frame.next,
        )
    } else {
        (program.operations.as_slice(), cursor.root_next)
    };
    let operation = operations
        .get(index as usize)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if !cursor.frames.is_empty()
        && (matches!(operation, Operation::Query { .. })
            || !(super::super::read_only_operation(operation)
                || super::terminal_operation(super::Family::LibraryChoice, operation)
                || matches!(operation, Operation::If { .. })))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(operation)
}
