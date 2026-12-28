use super::super::schedule_boundary_value;
// Typed operands for a copy exception and its delayed companion.
use super::super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, ability_value, bool_value,
    granted_keyword, int_value, object_value, player_value, token_definition_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [
        source,
        definition,
        controller,
        keyword,
        loses_soulbond,
        ability,
        boundary,
    ] = inputs
    else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::TokenCopyWithKeywordException,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TokenCopyWithKeywordException {
            source: object_value(registers, source.index)?.clone(),
            definition: token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
            keyword: granted_keyword(int_value(registers, keyword.index)?)?,
            loses_soulbond: bool_value(registers, loses_soulbond.index)?,
            ability: ability_value(registers, ability.index)?,
            boundary: schedule_boundary_value(registers, boundary.index)?,
        },
    ));
    Ok(())
}
