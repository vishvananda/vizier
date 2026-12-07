use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, minimum] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::WinIfArtifactNameGroupAtLeast,
        ));
    };
    let minimum = int_value(registers, minimum.index)?;
    if !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(&minimum) {
        return Err(EvaluationError::InvalidActionCount(minimum));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::WinIfArtifactNameGroupAtLeast {
            player: player_value(registers, player.index)?,
            minimum: u32::try_from(minimum)
                .map_err(|_| EvaluationError::InvalidActionCount(minimum))?,
        },
    ));
    Ok(())
}
