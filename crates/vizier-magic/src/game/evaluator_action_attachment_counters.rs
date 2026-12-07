use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, object_value, player_value,
    token_definition_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [attached_to, definition, controller, excluded] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CreateTokenWithAttachmentCounters,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CreateTokenWithAttachmentCounters {
            definition: token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
            attached_to: object_value(registers, attached_to.index)?.clone(),
            excluded: object_value(registers, excluded.index)?.clone(),
        },
    ));
    Ok(())
}
