//! "You may exile it. You may play that card this turn." The permission reads
//! the receipt of a move that is in an optional step, and that receipt is
//! bound in the step. The permission has nothing to read when the step is
//! declined (rules 608.2c and 609.3), so it is the last instruction of the
//! step.
//!
//! Work: one pass over the instructions of the program.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;

use oracle_ir_grammar::model::ir;

use super::play_grant::moved_by;

/// The results of the effects of a program.
fn makes(body: &ir::Program, result: u32) -> bool {
    body.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect { result: made, .. } if made.0 == result
        )
    })
}

/// Whether `instruction` is a permission for cards that `body` moved.
fn permits(instruction: &ir::Instruction, body: &ir::Program) -> bool {
    let ir::Instruction::Effect {
        operation: ir::Operation::CreateContinuousEffect { changes, .. },
        ..
    } = instruction
    else {
        return false;
    };
    !changes.is_empty()
        && changes.iter().all(|change| {
            matches!(
                change,
                ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. })
                    if moved_by(cards).is_some_and(|result| makes(body, result))
            )
        })
}

/// The instructions with each such permission inside the optional step that
/// moved its cards. The controller decides the step, as the permission is
/// theirs.
pub(super) fn joined(instructions: &[ir::Instruction]) -> Cow<'_, [ir::Instruction]> {
    let joins = |pair: &[ir::Instruction]| {
        matches!(
            pair,
            [
                ir::Instruction::Optional {
                    decider: ir::PlayerRef::AbilityController,
                    body,
                },
                permission,
            ] if permits(permission, body)
        )
    };
    if !instructions.windows(2).any(joins) {
        return Cow::Borrowed(instructions);
    }
    let mut found = Vec::with_capacity(instructions.len());
    let mut rest = instructions;
    while let Some((first, later)) = rest.split_first() {
        if joins(&rest[..rest.len().min(2)])
            && let ir::Instruction::Optional { decider, body } = first
            && let Some((permission, after)) = later.split_first()
        {
            let mut body = body.clone();
            body.instructions.push(permission.clone());
            found.push(ir::Instruction::Optional {
                decider: decider.clone(),
                body,
            });
            rest = after;
        } else {
            found.push(first.clone());
            rest = later;
        }
    }
    Cow::Owned(found)
}
