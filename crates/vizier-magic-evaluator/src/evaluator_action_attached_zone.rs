use vizier_rules::{ActionKind, Register};

use super::super::{CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile};

pub(super) fn position_in_library(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [position] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PositionAttachedObjectInLibrary,
        ));
    };
    let from_top = u32::try_from(super::super::int_value(registers, position.index)?)
        .ok()
        .filter(|position| *position > 0)
        .ok_or(EvaluationError::UnsupportedAction(
            ActionKind::PositionAttachedObjectInLibrary,
        ))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::PositionAttachedObjectInLibrary { from_top },
    ));
    Ok(())
}

pub(super) fn phase_out_until_next_untap(
    inputs: &[Register],
    _registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if !inputs.is_empty() {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::PhaseOutAttachedObjectUntilNextUntap,
        ));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::PhaseOutAttachedObjectUntilNextUntap,
    ));
    Ok(())
}
