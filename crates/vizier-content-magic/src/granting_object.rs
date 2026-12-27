//! The parameter of an activated program that names the permanent whose effect
//! grants the ability.

use vizier_rules::{Operation, Program, QueryKind, Register};

/// The object parameter that the engine binds, as the ability is activated, to
/// the permanent that grants it. A program states it by querying it.
#[must_use]
pub fn parameter(program: &Program) -> Option<Register> {
    queried(&program.operations).filter(|input| program.parameters.contains(input))
}

/// The input of the first query of the grantor, also inside a block. Work is
/// linear in the operations.
fn queried(operations: &[Operation]) -> Option<Register> {
    operations.iter().find_map(|operation| {
        if let Operation::Query {
            kind: QueryKind::GrantingObject,
            inputs,
            ..
        } = operation
        {
            return inputs.first().copied();
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return queried(then_operations).or_else(|| queried(else_operations));
        }
        if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
            operation
        {
            return queried(operations);
        }
        None
    })
}
