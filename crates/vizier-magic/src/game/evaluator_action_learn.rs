//! Evaluate the typed Lesson branch; resolution owns its physical card choice.
use super::super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    player_value,
};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::LearnLesson));
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::LearnLesson {
        player: player_value(registers, player.index)?,
    }));
    Ok(())
}
