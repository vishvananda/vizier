//! Inspect the homogeneous proposal domain of an already-verified batch.

use crate::{Operation, ProposalKind};

/// Returns the first proposal's domain. Verification separately requires all
/// proposals in a simultaneous block to have this same domain.
#[must_use]
pub fn simultaneous_proposal_kind(operations: &[Operation]) -> Option<ProposalKind> {
    first(operations, 0)
}

fn first(operations: &[Operation], depth: usize) -> Option<ProposalKind> {
    if depth > crate::MAXIMUM_OPERATION_DEPTH {
        return None;
    }
    operations.iter().find_map(|operation| match operation {
        Operation::ProposeEvent { kind, .. } => Some(*kind),
        Operation::ForEach { operations, .. } => first(operations, depth + 1),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => first(then_operations, depth + 1).or_else(|| first(else_operations, depth + 1)),
        _ => None,
    })
}

/// Whether an already-verified simultaneous block batches `LoseGame` actions.
#[must_use]
pub fn simultaneous_loses_game(operations: &[Operation]) -> bool {
    loses_game(operations, 0)
}

fn loses_game(operations: &[Operation], depth: usize) -> bool {
    if depth > crate::MAXIMUM_OPERATION_DEPTH {
        return false;
    }
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction {
            kind: crate::ActionKind::LoseGame,
            ..
        } => true,
        Operation::ForEach { operations, .. } => loses_game(operations, depth + 1),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => loses_game(then_operations, depth + 1) || loses_game(else_operations, depth + 1),
        _ => false,
    })
}
