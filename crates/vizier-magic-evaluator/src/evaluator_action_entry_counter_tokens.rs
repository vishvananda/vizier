//! Operands of a creation whose tokens enter with counters.

use vizier_rules::{ActionKind, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_value,
    player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported =
        || EvaluationError::UnsupportedAction(ActionKind::CreateTokensWithEntryCounters);
    let [definition, controller, count, counter, amount, copied @ ..] = inputs else {
        return Err(unsupported());
    };
    let copied = match copied {
        [] => None,
        [object] => Some(object_value(registers, object.index)?.clone()),
        [_, _, ..] => return Err(unsupported()),
    };
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count.max(0))
        .ok()
        .filter(|count| *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::InvalidTokenCount(count))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CreateTokensWithEntryCounters {
            definition: super::super::token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
            count,
            copied,
            counter: int_value(registers, counter.index)?,
            amount: int_value(registers, amount.index)?,
        },
    ));
    Ok(())
}
