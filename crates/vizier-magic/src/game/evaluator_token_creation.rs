//! Typed decoding of ordinary and combat token-creation proposals.
use super::{
    EvaluationError, ProgramEffect, RegisterFile, bool_value, int_value, player_value,
    token_definition_value,
};
use vizier_rules::Register;

pub(super) fn evaluate(
    registers: &RegisterFile,
    inputs: &[Register],
    operands: [Register; 3],
) -> Result<ProgramEffect, EvaluationError> {
    let [definition, player, count] = operands;
    let count_value = int_value(registers, count.index)?;
    let count = u16::try_from(count_value.max(0))
        .ok()
        .ok_or(EvaluationError::InvalidTokenCount(count_value))?;
    Ok(ProgramEffect::CreateToken {
        definition: token_definition_value(registers, definition.index)?,
        creation_colors: None,
        controller: player_value(registers, player.index)?,
        count,
        attacking: inputs
            .get(4)
            .map(|value| bool_value(registers, value.index))
            .transpose()?
            .unwrap_or(false),
        tapped: inputs
            .get(3)
            .map(|value| bool_value(registers, value.index))
            .transpose()?
            .unwrap_or(false),
    })
}

pub(in crate::game) mod meld {
    //! Evaluate the typed meld operands before any state mutation.
    use crate::game::evaluator::{
        CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, ability_value, bool_value,
        player_value, target_value,
    };
    use vizier_rules::{ActionKind, Register};

    pub(in crate::game) fn evaluate(
        inputs: &[Register],
        registers: &RegisterFile,
        effects: &mut Vec<ProgramEffect>,
    ) -> Result<(), EvaluationError> {
        let [source, partner, ability, controller, attacking] = inputs else {
            return Err(EvaluationError::UnsupportedAction(ActionKind::MeldObjects));
        };
        effects.push(ProgramEffect::CoreAction(CoreActionEffect::MeldObjects {
            source: target_value(registers, source.index)?.clone(),
            partner: target_value(registers, partner.index)?.clone(),
            ability: ability_value(registers, ability.index)?,
            controller: player_value(registers, controller.index)?,
            attacking: bool_value(registers, attacking.index)?,
        }));
        Ok(())
    }
}
