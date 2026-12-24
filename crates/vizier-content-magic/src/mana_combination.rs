//! Mana programs whose mana can be of any combination of colors.

use vizier_rules::{ActionKind, Operation, Program, RESOURCE_VALIDATION_COMBINATION};

/// Whether the one resource action of a mana program leaves the division of
/// its mana among the offered colors to the activation.
#[must_use]
pub fn mana_combination(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        let Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs,
            ..
        } = operation
        else {
            return false;
        };
        inputs.last().is_some_and(|validation| {
            program.operations.iter().any(|constant| {
                matches!(constant, Operation::ConstInt { out, value }
                    if out == validation && *value == RESOURCE_VALIDATION_COMBINATION)
            })
        })
    })
}
