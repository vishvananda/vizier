//! Validate hideaway's tagged procedure and bounded inspection count once.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, int_value,
    player_value,
};
use vizier_rules::{ActionKind, HideawayProcedureKind};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, mode, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Hideaway));
    };
    let tag = int_value(registers, mode.index)?;
    let kind = u8::try_from(tag)
        .ok()
        .and_then(HideawayProcedureKind::from_tag)
        .ok_or(EvaluationError::UnsupportedAction(ActionKind::Hideaway))?;
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|count| *count <= bound)
        .ok_or(EvaluationError::InvalidActionCount(count))?;
    if kind == HideawayProcedureKind::ReturnToHand && count != 0 {
        return Err(EvaluationError::InvalidActionCount(i64::from(count)));
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Hideaway {
        player: player_value(registers, player.index)?,
        kind,
        count,
    }));
    Ok(())
}
