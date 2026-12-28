//! Typed operands of a copy effect on permanents.
use super::super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, bool_value, object_set_value,
    token_definition_value,
};
use super::super::duration_value;
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::BecomeCopy);
    let [affected, copied, duration, retain_ability, exceptions @ ..] = inputs else {
        return Err(unsupported);
    };
    let definition = match exceptions {
        [] => None,
        [definition] => Some(token_definition_value(registers, definition.index)?),
        [_, _, ..] => return Err(unsupported),
    };
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::BecomeCopy {
        affected: object_set_value(registers, affected.index)?.to_vec(),
        copied: object_set_value(registers, copied.index)?.to_vec(),
        duration: duration_value(registers, duration.index)?,
        retain_ability: bool_value(registers, retain_ability.index)?,
        definition,
    }));
    Ok(())
}
