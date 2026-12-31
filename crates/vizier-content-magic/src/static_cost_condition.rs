//! A spell's own reduction that its ability's condition program qualifies.
//! The restriction holds only the amount (rule 601.2f).

use vizier_rules::{Operation, Program, RestrictionKind};

use crate::{CostTargetRole, StaticCostModifier, StaticCostModifierError};

pub(crate) fn decode(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [operations @ .., Operation::Return] = program.operations.as_slice() else {
        return Err(StaticCostModifierError);
    };
    let (operations, colored) = crate::static_cost_filtered::colored(operations)?;
    let [
        Operation::ConstInt { out, value },
        rest @ ..,
        Operation::EmitRestriction { kind, inputs },
    ] = operations
    else {
        return Err(StaticCostModifierError);
    };
    // A second operand of a target condition names what the target is.
    let target = match (rest, inputs.as_slice()) {
        ([], [amount]) if amount == out => CostTargetRole::Permanent,
        ([Operation::ConstInt { out: flag, value }], [amount, second])
            if amount == out
                && second == flag
                && matches!(
                    kind,
                    RestrictionKind::SelfSpellCostReductionIfTargetMatches
                        | RestrictionKind::SelfSpellCostIncreaseIfTargetMatches
                ) =>
        {
            [
                CostTargetRole::Spell,
                CostTargetRole::Card,
                CostTargetRole::StackObject,
            ]
            .into_iter()
            .find(|role| role.operand() == Some(*value))
            .ok_or(StaticCostModifierError)?
        }
        _ => return Err(StaticCostModifierError),
    };
    let generic = u32::try_from(*value)
        .ok()
        .filter(|amount| *amount > 0 || colored.is_some())
        .ok_or(StaticCostModifierError)?;
    if *kind == RestrictionKind::SelfSpellCostReductionIfCondition {
        return Ok(StaticCostModifier::SelfSpellReductionIfCondition { generic, colored });
    }
    if *kind == RestrictionKind::SelfSpellCostIncreaseIfTargetMatches && colored.is_none() {
        return Ok(StaticCostModifier::SelfSpellIncreaseIfTargetMatches { generic, target });
    }
    if *kind == RestrictionKind::SelfSpellCostReductionIfTargetMatches {
        return Ok(StaticCostModifier::SelfSpellReductionIfTargetMatches {
            generic,
            colored,
            target,
        });
    }
    Err(StaticCostModifierError)
}
