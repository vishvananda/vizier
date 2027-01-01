//! Generic reductions for spells matching choices made as the source entered.
use std::collections::BTreeSet;

use crate::{StaticCostModifier, StaticCostModifierError};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, Register, RestrictionKind, ValueType,
};

#[cfg(test)]
pub(crate) fn program(generic: u32) -> Program {
    reduction(RestrictionKind::SpellCostReductionForChosenCardType, generic)
}

fn reduction(kind: RestrictionKind, generic: u32) -> Program {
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
                kind,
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
            kind,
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
    let modifier = if *kind == RestrictionKind::SpellCostReductionForChosenCardType {
        StaticCostModifier::SpellChosenCardTypeReduction { generic }
    } else if *kind == RestrictionKind::SpellCostReductionPerChosenColor {
        StaticCostModifier::SpellChosenColorReduction { generic }
    } else {
        return Err(StaticCostModifierError);
    };
    if program != &reduction(*kind, generic) {
        return Err(StaticCostModifierError);
    }
    Ok(modifier)
}

#[cfg(test)]
#[path = "static_cost_chosen_card_type_tests.rs"]
mod tests;
