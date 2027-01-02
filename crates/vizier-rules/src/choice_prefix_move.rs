//! Where a resolution waits before it does an instruction.
//!
//! A player can choose where a discarded card goes before the instruction
//! discards it (rules 614.1 and 701.9a). The owner of a commander answers
//! before an instruction puts it into a hand or a library (rule 903.9b). The
//! program has no instruction for these questions, so the wait names the
//! instruction that the answer changes.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{ChoicePosition, Pause, StagedChoice, collect, read_only, rebuild, split};
use crate::register_flow::blocks;
use crate::{Operation, Program};

/// Whether the instruction can move a card. A group of simultaneous events is
/// one instruction (rule 608.2e), and so is a move with what its result does.
pub(super) fn acts(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Simultaneous { .. } | Operation::ProposeZoneMoveThen { .. }
    ) || blocks(operation).is_empty()
        && !read_only(operation)
        && !matches!(operation, Operation::Return | Operation::Fail { .. })
}

/// Every instruction that can move a card, in program order. The result is
/// `None` if a loop over objects or a loop in a loop holds one.
#[must_use]
pub fn acting_positions(program: &Program) -> Option<Vec<ChoicePosition>> {
    let mut found = Vec::new();
    collect(
        &program.operations,
        &acts,
        true,
        &mut Vec::new(),
        &mut found,
    )
    .then_some(found)
}

/// Whether the resolution changes nothing before this instruction, so that a
/// rebuild from the start reaches it.
#[must_use]
pub fn acts_first(program: &Program, position: &ChoicePosition) -> bool {
    split(program, position).is_some_and(|split| {
        split.each.is_none()
            && split
                .before
                .iter()
                .all(|(_, _, operation)| read_only(operation))
    })
}

/// `staged_choice` for a position in `acting_positions`.
#[must_use]
pub fn staged_act(program: &Program, position: &ChoicePosition) -> Option<StagedChoice> {
    rebuild(program, position, Pause::Act).ok()
}
