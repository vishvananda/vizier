use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
    subtype_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, amount, subtype] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Amass));
    };
    let amount = u16::try_from(int_value(registers, amount.index)?)
        .ok()
        .filter(|amount| *amount > 0 && *amount <= MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::UnsupportedAction(ActionKind::Amass))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Amass {
        controller: player_value(registers, player.index)?,
        amount,
        subtype: subtype_value(registers, subtype.index)?.to_owned(),
    }));
    Ok(())
}
