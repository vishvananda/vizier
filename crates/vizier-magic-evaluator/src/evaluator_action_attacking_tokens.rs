//! Decode the typed token instruction before planning its public mutations.
use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, ability_value, int_value,
    player_value, token_definition_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [definition, controller, count, ability, boundary] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::AttackingTokenBatchWithDelayedSacrifice,
        ));
    };
    // A number that the card defines can be negative (rule 107.1b).
    let amount = int_value(registers, count.index)?.max(0);
    let count = u16::try_from(amount).map_err(|_| {
        EvaluationError::UnsupportedAction(ActionKind::AttackingTokenBatchWithDelayedSacrifice)
    })?;
    if count > vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::AttackingTokenBatchWithDelayedSacrifice,
        ));
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice {
            definition: token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
            count,
            ability: ability_value(registers, ability.index)?,
            boundary: super::schedule_boundary_value(registers, boundary.index)?,
        },
    ));
    Ok(())
}

pub(super) fn evaluate_copies(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::CreateCopiesForEachOpponent;
    let [copied, definition, ability, boundary] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CreateCopiesForEachOpponent {
            copied: super::object_value(registers, copied.index)?.clone(),
            definition: token_definition_value(registers, definition.index)?,
            ability: ability_value(registers, ability.index)?,
            boundary: super::schedule_boundary_value(registers, boundary.index)?,
        },
    ));
    Ok(())
}

/// The same typed operands create an ordinary batch; negative quantities create none.
pub(super) fn evaluate_batch(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let kind = ActionKind::CreationBatchWithDelayedEffect;
    let [definition, controller, count, ability, boundary] = inputs else {
        return Err(EvaluationError::UnsupportedAction(kind));
    };
    let amount = int_value(registers, count.index)?.max(0);
    let count = u16::try_from(amount)
        .ok()
        .filter(|count| *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::UnsupportedAction(kind))?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::CreationBatchWithDelayedEffect {
            definition: token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
            count,
            ability: ability_value(registers, ability.index)?,
            boundary: super::schedule_boundary_value(registers, boundary.index)?,
        },
    ));
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{CoreActionEffect, ProgramEffect, Register, RegisterFile, evaluate};
    use crate::RuntimeValue;
    use vizier_content_magic::{AbilityDefId, TokenDefId};
    use vizier_core::PlayerId;
    use vizier_rules::ValueType;

    pub fn operands_preserve_batch_and_reject_invalid_counts() {
        let inputs = [
            Register::new(0, ValueType::Definition),
            Register::new(1, ValueType::Player),
            Register::new(2, ValueType::Int),
            Register::new(3, ValueType::Ability),
            Register::new(4, ValueType::ScheduleBoundary),
        ];
        let mut registers = RegisterFile::new(5);
        let definition = TokenDefId::from_index(4);
        let ability = AbilityDefId::from_index(9);
        let controller = PlayerId(2);
        let boundary = vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End);
        registers.insert(0, RuntimeValue::TokenDefinition(definition));
        registers.insert(1, RuntimeValue::Player(controller));
        registers.insert(3, RuntimeValue::Ability(ability));
        registers.insert(4, RuntimeValue::ScheduleBoundary(boundary));
        for count in [0, 1, 3, i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)] {
            registers.insert(2, RuntimeValue::Int(count));
            let mut effects = Vec::new();
            evaluate(&inputs, &registers, &mut effects).unwrap();
            assert_eq!(
                effects,
                vec![ProgramEffect::CoreAction(
                    CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice {
                        definition,
                        controller,
                        count: u16::try_from(count).unwrap(),
                        ability,
                        boundary,
                    }
                )]
            );
        }
        // A negative number that a card defines creates no token (rule 107.1b).
        for count in [-1, i64::MIN] {
            registers.insert(2, RuntimeValue::Int(count));
            let mut effects = Vec::new();
            evaluate(&inputs, &registers, &mut effects).unwrap();
            assert_eq!(
                effects,
                vec![ProgramEffect::CoreAction(
                    CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice {
                        definition,
                        controller,
                        count: 0,
                        ability,
                        boundary,
                    }
                )]
            );
        }
        for count in [i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1, i64::MAX] {
            registers.insert(2, RuntimeValue::Int(count));
            let mut effects = Vec::new();
            assert!(evaluate(&inputs, &registers, &mut effects).is_err());
            assert!(effects.is_empty());
        }
        assert!(evaluate(&inputs[..4], &registers, &mut Vec::new()).is_err());
    }
}
