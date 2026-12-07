use vizier_rules::{ActionKind, Register};

use super::{
    EvaluationError, ProgramEffect, RegisterFile, bool_value, player_value, region_value,
    target_value,
};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (source, destination, controller, tapped) = match (kind, inputs) {
        (ActionKind::MoveAttachedObject, [source, destination, controller, face_down]) => {
            if bool_value(registers, face_down.index)? {
                effects.push(ProgramEffect::CoreAction(
                    super::CoreActionEffect::ExileObjectFaceDown {
                        target: target_value(registers, source.index)?.clone(),
                        destination: region_value(registers, destination.index)?,
                        controller: player_value(registers, controller.index)?,
                    },
                ));
                return Ok(());
            }
            (source, destination, controller, false)
        }
        (
            ActionKind::RelocateAttachedObjectWithTapState,
            [source, destination, controller, tapped],
        ) => (
            source,
            destination,
            controller,
            bool_value(registers, tapped.index)?,
        ),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    effects.push(ProgramEffect::MoveAttachedObject {
        source: target_value(registers, source.index)?.clone(),
        destination: region_value(registers, destination.index)?,
        controller: player_value(registers, controller.index)?,
        tapped,
    });
    Ok(())
}
