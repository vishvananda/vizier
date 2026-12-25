//! The parameter of an activated program that names the permanent whose effect
//! grants the ability.

use vizier_rules::{Operation, Program, QueryKind, Register};

/// The object parameter that the engine binds, as the ability is activated, to
/// the permanent that grants it. A program states it by querying it.
#[must_use]
pub fn parameter(program: &Program) -> Option<Register> {
    program.operations.iter().find_map(|operation| {
        if let Operation::Query {
            kind: QueryKind::GrantingObject,
            inputs,
            ..
        } = operation
        {
            inputs
                .first()
                .copied()
                .filter(|input| program.parameters.contains(input))
        } else {
            None
        }
    })
}
