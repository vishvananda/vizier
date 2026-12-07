use vizier_rules::{ActionKind, Register};

use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, draw_count, choose_count, life_cost] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ThisTurnDrawnCardsLifeSettlement,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ThisTurnDrawnCardsLifeSettlement {
            player: player_value(registers, player.index)?,
            draw_count: int_value(registers, draw_count.index)?,
            choose_count: int_value(registers, choose_count.index)?,
            life_cost: int_value(registers, life_cost.index)?,
        },
    ));
    Ok(())
}
