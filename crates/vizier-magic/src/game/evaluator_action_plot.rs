use super::super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    int_value, player_value, target_value,
};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    let result = match (kind, inputs) {
        (ActionKind::PlotCard, [target, player]) => (|| {
            Ok(CoreActionEffect::PlotCard {
                target: target_value(registers, target.index)?.clone(),
                player: player_value(registers, player.index)?,
            })
        })(),
        (ActionKind::PlotLibraryTop, [player, count]) => (|| {
            let value = int_value(registers, count.index)?;
            let count = u16::try_from(value)
                .ok()
                .filter(|count| *count > 0 && *count <= bound)
                .ok_or(EvaluationError::InvalidActionCount(value))?;
            Ok(CoreActionEffect::PlotLibraryTop {
                player: player_value(registers, player.index)?,
                count,
            })
        })(),
        _ => return None,
    };
    Some(result.map(|effect| effects.push(ProgramEffect::CoreAction(effect))))
}
