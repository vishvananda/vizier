//! Recruit shares the canonical draw/discard queue; its typed instruction owns the reward.
use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, player_value,
    token_definition_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [definition, player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Recruit));
    };
    token_definition_value(registers, definition.index)?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::DrawThenDiscardChosen {
            player: player_value(registers, player.index)?,
            draw_count: 1,
            discard_count: 1,
            only_if_drawn: false,
        },
    ));
    Ok(())
}
