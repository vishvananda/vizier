//! Explicit entry tap state on the canonical object-relocation action.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, bool_value, player_value,
    region_value, target_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, destination, controller, tapped] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::ZoneMoveWithTapState,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::ZoneMoveWithTapState {
            target: target_value(registers, target.index)?.clone(),
            destination: region_value(registers, destination.index)?,
            controller: player_value(registers, controller.index)?,
            tapped: bool_value(registers, tapped.index)?,
        },
    ));
    Ok(())
}
