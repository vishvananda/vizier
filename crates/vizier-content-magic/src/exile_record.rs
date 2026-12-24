//! CR 607.2a. A program reads the record of the cards that its source
//! exiled when it selects them from that record.

use vizier_rules::{Operation, PlayPermissionCards, Program, RestrictionKind, SelectorKind};

/// Whether a program reads the record. The engine writes the record only for
/// the cards of an object that has such a program.
#[must_use]
pub fn reads_exile_record(program: &Program) -> bool {
    let mut blocks = vec![program.operations.as_slice()];
    while let Some(block) = blocks.pop() {
        for operation in block {
            if let Operation::Select { selector, .. } = operation
                && *selector == SelectorKind::ObjectsExiledWithObject
            {
                return true;
            }
            if let Operation::EmitRestriction { kind, .. } = operation
                && *kind == RestrictionKind::LookAtExiledWithSource
            {
                return true;
            }
            if let Operation::EmitPlayPermission { permission, .. } = operation
                && permission.cards == PlayPermissionCards::ExiledWith
            {
                return true;
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                blocks.push(then_operations);
                blocks.push(else_operations);
            }
            if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                blocks.push(operations);
            }
        }
    }
    false
}
