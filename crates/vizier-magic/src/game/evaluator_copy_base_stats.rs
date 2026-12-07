//! Typed copy operands retain the source's live or last-known reference.
use super::{
    EvaluationError, ProgramEffect, Register, RegisterFile, int_value, object_value, player_value,
};
pub(super) fn evaluate(
    kind: vizier_rules::ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, definition, player, power, toughness] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    effects.push(ProgramEffect::CopyObjectWithBaseStats {
        token_characteristics: kind == vizier_rules::ActionKind::InstantiateCopy,
        copied: object_value(registers, source.index)?.clone(),
        definition: super::super::token_definition_value(registers, definition.index)?,
        controller: player_value(registers, player.index)?,
        power: int_value(registers, power.index)?,
        toughness: int_value(registers, toughness.index)?,
    });
    Ok(())
}
