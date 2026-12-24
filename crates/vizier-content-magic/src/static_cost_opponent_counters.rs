use crate::{CounterKind, OpponentCounterThreshold, StaticCostModifier, StaticCostModifierError};
use vizier_rules::{Operation, Program, RestrictionKind};

pub(crate) fn decode(program: &Program) -> Result<StaticCostModifier<'_>, StaticCostModifierError> {
    let [
        Operation::ConstInt {
            out: a,
            value: amount,
        },
        Operation::ConstInt {
            out: c,
            value: counter,
        },
        Operation::ConstInt {
            out: n,
            value: count,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::SelfSpellCostReductionIfOpponentCounters,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticCostModifierError);
    };
    if inputs != &[*a, *c, *n] {
        return Err(StaticCostModifierError);
    }
    Ok(StaticCostModifier::SelfSpellReductionIfOpponentCounters {
        generic: u32::try_from(*amount)
            .ok()
            .filter(|n| *n > 0)
            .ok_or(StaticCostModifierError)?,
        condition: OpponentCounterThreshold {
            counter: CounterKind::from_runtime_tag(*counter).ok_or(StaticCostModifierError)?,
            count: u32::try_from(*count)
                .ok()
                .filter(|n| *n > 0)
                .ok_or(StaticCostModifierError)?,
        },
    })
}
