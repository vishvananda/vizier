//! Lower the already evaluated waterbend operands to one ordered request.
use super::super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    int_value, player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [payer, cost, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::WaterbendOrDiscard,
        ));
    };
    let cost = u32::try_from(int_value(registers, cost.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::WaterbendOrDiscard))?;
    let discard_count = u16::try_from(int_value(registers, count.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::WaterbendOrDiscard))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DiscardUnlessWaterbend(crate::state::WaterbendInstruction {
            player: player_value(registers, payer.index)?,
            cost,
            discard_count,
        }),
    ));
    Ok(())
}
