use super::{
    EvaluationError, ProgramEffect, Register, RegisterFile, bool_value, int_value, player_value,
    target_value,
};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, selection, unlock, player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::RoomDoorChange,
        ));
    };
    let value = int_value(registers, selection.index)?;
    let selection = u8::try_from(value)
        .ok()
        .and_then(vizier_content_magic::RoomUnlock::from_tag)
        .ok_or(EvaluationError::InvalidActionCount(value))?;
    effects.push(ProgramEffect::RoomDoorChange {
        target: target_value(registers, target.index)?.clone(),
        selection,
        unlock: bool_value(registers, unlock.index)?,
        player: player_value(registers, player.index)?,
    });
    Ok(())
}
