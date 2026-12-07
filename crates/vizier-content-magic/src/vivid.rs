//! Typed programs for consumers of the controlled-permanent color set.
use crate::{CharacteristicCount, StaticCostModifier, StaticCostModifierError};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    RestrictionKind, ValueType,
};

#[must_use]
pub fn mana() -> Program {
    crate::craft::counted_colors_mana(CharacteristicCount::SourceControllerColor)
}

#[must_use]
pub fn draw() -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: vec![],
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DrawProposal]),
        operations: vec![
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledPermanentColorCount,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn cost(amount: u32) -> Program {
    let number = Register::new(0, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::from([Capability::CostCalculation]),
        operations: vec![
            Operation::ConstInt {
                out: number,
                value: i64::from(amount),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::SelfSpellCostReductionPerControlledColor,
                inputs: vec![number],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode_cost(
    program: &Program,
) -> Result<StaticCostModifier, StaticCostModifierError> {
    let [
        Operation::ConstInt { value, .. },
        Operation::EmitRestriction {
            kind: RestrictionKind::SelfSpellCostReductionPerControlledColor,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    let generic = u32::try_from(*value)
        .ok()
        .filter(|n| *n > 0)
        .ok_or(StaticCostModifierError)?;
    if program != &cost(generic) {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SelfSpellReductionPerControlledColor { generic })
}

#[cfg(test)]
#[path = "vivid_tests.rs"]
pub(crate) mod tests;
