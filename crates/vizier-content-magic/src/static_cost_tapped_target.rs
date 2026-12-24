//! The self spell reduction uses the ordinary typed cost modifier pipeline.

use crate::{StaticCostModifier, StaticCostModifierError};
use vizier_rules::{Operation, Program, RestrictionKind};

pub(crate) fn decode(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if inputs.as_slice() != [*amount_register] {
        return Err(StaticCostModifierError);
    }
    let generic = u32::try_from(*amount)
        .ok()
        .filter(|amount| *amount > 0)
        .ok_or(StaticCostModifierError)?;
    Ok(StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { generic })
}
