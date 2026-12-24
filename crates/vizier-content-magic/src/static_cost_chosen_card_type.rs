//! Typed generic reduction for spells matching a source's chosen card type.
use std::collections::BTreeSet;

use crate::{StaticCostModifier, StaticCostModifierError};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, Register, RestrictionKind, ValueType,
};

pub(crate) fn program(generic: u32) -> Program {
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
                kind: RestrictionKind::SpellCostReductionForChosenCardType,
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
            kind: RestrictionKind::SpellCostReductionForChosenCardType,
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
    if program != &self::program(generic) {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SpellChosenCardTypeReduction { generic })
}

#[cfg(test)]
#[path = "static_cost_chosen_card_type_tests.rs"]
mod tests;
