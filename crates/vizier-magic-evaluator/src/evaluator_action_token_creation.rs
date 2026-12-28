//! Evaluates the generic attached-token action's typed operands.
use super::super::{
    EvaluationError, ProgramEffect, RegisterFile, player_value, target_value,
    token_definition_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if kind == ActionKind::TokenCreationWithSourceAttachment {
        return Some((|| {
            let [definition, controller] = inputs else {
                return Err(EvaluationError::UnsupportedAction(kind));
            };
            effects.push(ProgramEffect::TokenCreationWithSourceAttachment {
                definition: token_definition_value(registers, definition.index)?,
                controller: player_value(registers, controller.index)?,
            });
            Ok(())
        })());
    }
    if !matches!(
        kind,
        ActionKind::TokenCreationAttached | ActionKind::ReflexiveAttachedCreation
    ) {
        return None;
    }
    Some((|| {
        let inputs = if kind == ActionKind::ReflexiveAttachedCreation {
            let [target, definition, controller, ordinal] = inputs else {
                return Err(EvaluationError::UnsupportedAction(kind));
            };
            u32::try_from(super::super::int_value(registers, ordinal.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
            vec![*target, *definition, *controller]
        } else {
            inputs.to_vec()
        };
        let [target, definition, controller] = inputs.as_slice() else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        effects.push(ProgramEffect::TokenCreationAttached {
            target: target_value(registers, target.index)?.clone(),
            definition: token_definition_value(registers, definition.index)?,
            controller: player_value(registers, controller.index)?,
        });
        Ok(())
    })())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::super::super::{ProgramEffect, RuntimeValue, evaluate};
    use super::ActionKind;
    use crate::state::TargetRef;
    use crate::test_queries::NoQueries;
    use std::collections::BTreeSet;
    use vizier_content_magic::TokenDefId;
    use vizier_core::{ObjectId, PlayerId};
    use vizier_rules::{
        Capability, Operation, Program, ProgramKind, Register, RulesetBuilder, ValueType,
    };

    pub fn attached_token_preserves_definition_destination_and_controller() {
        let target = Register::new(0, ValueType::Target);
        let definition = Register::new(1, ValueType::Definition);
        let controller = Register::new(2, ValueType::Player);
        let capabilities = BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::TokenCreationAttached),
        ]);
        let mut builder = RulesetBuilder::default();
        for capability in &capabilities {
            builder.provide_capability(*capability);
        }
        let ruleset = builder.freeze().expect("ruleset");
        for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
            let program = Program {
                version: vizier_rules::IR_VERSION,
                continuation_version: vizier_rules::CONTINUATION_VERSION,
                kind,
                parameters: vec![target, definition, controller],
                captures: Vec::new(),
                required_capabilities: capabilities.clone(),
                operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::TokenCreationAttached,
                        inputs: vec![target, definition, controller],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::Return,
                ],
            };
            let destination = TargetRef::Object(ObjectId::from_parts(17, 1));
            let token = TokenDefId::from_index(3);
            let player = PlayerId(2);
            assert_eq!(
                evaluate(
                    &NoQueries,
                    &ruleset,
                    &program,
                    vec![
                        RuntimeValue::Target(destination.clone()),
                        RuntimeValue::TokenDefinition(token),
                        RuntimeValue::Player(player)
                    ]
                ),
                Ok(vec![ProgramEffect::TokenCreationAttached {
                    target: destination,
                    definition: token,
                    controller: player
                }])
            );
            assert!(
                evaluate(
                    &NoQueries,
                    &ruleset,
                    &program,
                    vec![
                        RuntimeValue::Bool(true),
                        RuntimeValue::TokenDefinition(token),
                        RuntimeValue::Player(player)
                    ]
                )
                .is_err()
            );
        }
    }
}
