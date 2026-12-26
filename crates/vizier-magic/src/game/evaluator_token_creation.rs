//! Typed decoding of ordinary and combat token-creation proposals.
use super::{
    EvaluationError, ProgramEffect, RegisterFile, TokenAttack, bool_value, int_value, player_value,
    token_definition_value,
};
use crate::state::TargetRef;
use vizier_rules::{Register, ValueType};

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
    let tapped = inputs
        .get(3)
        .map(|value| bool_value(registers, value.index))
        .transpose()?
        .unwrap_or(false);
    // A player in the fifth input is the player that the effect states, and a
    // sixth input then says whether that player's planeswalkers serve too.
    let stated = inputs
        .get(4)
        .filter(|value| value.value_type == ValueType::Player);
    // A target in the fifth input is the attacking creature that the tokens
    // enter blocking.
    let blocked = inputs
        .get(4)
        .filter(|value| value.value_type == ValueType::Target);
    let (attacking, size) = if let Some(attacker) = blocked {
        let attacking = match crate::game::evaluator::target_value(registers, attacker.index)? {
            TargetRef::Object(attacker) => TokenAttack::Blocking(*attacker),
            TargetRef::Player(_) | TargetRef::Team(_) => TokenAttack::Not,
        };
        (attacking, None)
    } else if let Some(player) = stated {
        let player = player_value(registers, player.index)?;
        let side = inputs
            .get(5)
            .map(|value| bool_value(registers, value.index))
            .transpose()?
            .unwrap_or(false);
        let attacking = if side {
            TokenAttack::Side(player)
        } else {
            TokenAttack::Stated(player)
        };
        (attacking, None)
    } else {
        let chosen = inputs
            .get(4)
            .map(|value| bool_value(registers, value.index))
            .transpose()?
            .unwrap_or(false);
        let attacking = if chosen {
            TokenAttack::Chosen
        } else {
            TokenAttack::Not
        };
        (attacking, inputs.get(5))
    };
    Ok(ProgramEffect::CreateToken {
        definition: token_definition_value(registers, definition.index)?,
        creation_colors: None,
        creation_x: size
            .map(|value| int_value(registers, value.index))
            .transpose()?,
        // A seventh input is a toughness that differs from the sixth.
        creation_toughness: size
            .and(inputs.get(6))
            .map(|value| int_value(registers, value.index))
            .transpose()?,
        controller: player_value(registers, player.index)?,
        count,
        attacking,
        tapped,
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
