//! A grant instance carries its multiplicity through the shared ability layer.
use vizier_rules::{ContributionKind, Operation, Program};

pub(crate) fn independent_contribution(ordinal: u32) -> Program {
    let mut program = crate::compiler_static::targeted_grant_ability_program(ordinal, false);
    for operation in &mut program.operations {
        if let Operation::EmitContribution {
            kind: ContributionKind::GrantAbility,
            inputs,
        } = operation
        {
            *operation = Operation::EmitContribution {
                kind: ContributionKind::GrantAbilityInstance,
                inputs: std::mem::take(inputs),
            };
        }
    }
    program
}
