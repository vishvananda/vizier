//! Typed operands for optional copies aimed at opponents outside the attack.
#[path = "evaluator_action_copy_card.rs"]
mod copy_card;
use super::super::{
    EvaluationError, ProgramEffect, RegisterFile, ability_value, object_value, player_value,
    token_definition_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if let Some(result) = copy_card::evaluate(kind, inputs, registers, effects) {
        return Some(result);
    }
    if kind != ActionKind::OfferAttackingCopiesForOtherOpponents {
        return None;
    }
    Some((|| {
        let [source, definition, ability, defender] = inputs else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::AttackingCopies {
            source: object_value(registers, source.index)?.clone(),
            definition: token_definition_value(registers, definition.index)?,
            ability: ability_value(registers, ability.index)?,
            defending_player: player_value(registers, defender.index)?,
        });
        Ok(())
    })())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{ActionKind, ProgramEffect, Register, RegisterFile, evaluate};
    use crate::RuntimeValue;
    use crate::state::ObjectReference;
    use vizier_content_magic::{AbilityDefId, TokenDefId};
    use vizier_core::{ObjectId, PlayerId};
    use vizier_rules::ValueType;

    pub fn copy_operands_preserve_source_definition_and_excluded_defender() {
        let inputs = [
            Register::new(0, ValueType::Object),
            Register::new(1, ValueType::Definition),
            Register::new(2, ValueType::Ability),
            Register::new(3, ValueType::Player),
        ];
        let source = ObjectReference::Live(ObjectId::from_parts(7, 3));
        let mut registers = RegisterFile::new(4);
        registers.insert(0, RuntimeValue::Object(source.clone()));
        registers.insert(1, RuntimeValue::TokenDefinition(TokenDefId::from_index(4)));
        registers.insert(2, RuntimeValue::Ability(AbilityDefId::from_index(9)));
        registers.insert(3, RuntimeValue::Player(PlayerId(3)));
        let mut effects = Vec::new();
        assert_eq!(
            evaluate(
                ActionKind::OfferAttackingCopiesForOtherOpponents,
                &inputs,
                &registers,
                &mut effects
            ),
            Some(Ok(()))
        );
        assert_eq!(
            effects,
            [ProgramEffect::AttackingCopies {
                source,
                definition: TokenDefId::from_index(4),
                ability: AbilityDefId::from_index(9),
                defending_player: PlayerId(3)
            }]
        );
        assert!(
            evaluate(
                ActionKind::OfferAttackingCopiesForOtherOpponents,
                &inputs[..3],
                &registers,
                &mut effects
            )
            .unwrap()
            .is_err()
        );
    }
}
