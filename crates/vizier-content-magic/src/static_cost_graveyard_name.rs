//! Generic spell cost reduction for cards sharing a name in the caster's graveyard.

use std::collections::BTreeSet;

use crate::{StaticCostModifier, StaticCostModifierError};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, Register, RestrictionKind, ValueType,
};

/// Builds the canonical contribution. A valid reduction has a positive amount.
#[must_use]
pub fn spell_graveyard_name_reduction_program(generic: u32) -> Program {
    let amount = Register::new(0, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::from([Capability::CostCalculation]),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: i64::from(generic),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SpellCostReductionPerGraveyardName,
                inputs: vec![amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCostReductionPerGraveyardName,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*out] {
        return Err(StaticCostModifierError);
    }
    let generic = u32::try_from(*value)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or(StaticCostModifierError)?;
    if program != &spell_graveyard_name_reduction_program(generic) {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SpellGraveyardNameReduction { generic })
}

#[cfg(test)]
#[path = "static_cost_graveyard_name_tests.rs"]
mod tests;
