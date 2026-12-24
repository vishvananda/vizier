//! A spell's own reduction for each one that its ability's condition program
//! counts. The restriction holds the printed amount and the register of the
//! count (rule 601.2f).

use vizier_rules::{Operation, Program, RestrictionKind};

use crate::{StaticCostModifier, StaticCostModifierError};

pub(crate) fn decode(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [operations @ .., Operation::Return] = program.operations.as_slice() else {
        return Err(StaticCostModifierError);
    };
    let (operations, colored) = crate::static_cost_filtered::colored(operations)?;
    let [
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::ConstInt {
            out: count_register,
            value: register,
        },
        Operation::EmitRestriction { kind, inputs },
    ] = operations
    else {
        return Err(StaticCostModifierError);
    };
    let flashback = *kind == RestrictionKind::SelfSpellCostReductionByCountOfFlashback;
    if !flashback && *kind != RestrictionKind::SelfSpellCostReductionByCount {
        return Err(StaticCostModifierError);
    }
    if inputs.as_slice() != [*amount_register, *count_register] {
        return Err(StaticCostModifierError);
    }
    let generic = u32::try_from(*amount)
        .ok()
        .filter(|amount| *amount > 0 || colored.is_some())
        .ok_or(StaticCostModifierError)?;
    let register = u16::try_from(*register).map_err(|_| StaticCostModifierError)?;
    Ok(StaticCostModifier::SelfSpellReductionByCount {
        generic,
        register,
        colored,
        flashback,
    })
}
