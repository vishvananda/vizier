//! Typed operands for the incubate keyword action.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};
use vizier_rules::Register;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [definition, controller, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::Incubate,
        ));
    };
    let amount = int_value(registers, amount.index)?.max(0);
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Incubate {
        definition: super::super::token_definition_value(registers, definition.index)?,
        controller: player_value(registers, controller.index)?,
        amount,
    }));
    Ok(())
}

/// One creation event of one token for each repetition (rule 701.16a).
pub(super) fn evaluate_separately(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [definition, controller, times] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::CreateTokensSeparately,
        ));
    };
    let times = int_value(registers, times.index)?.max(0);
    if times > i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(EvaluationError::InvalidTokenCount(times));
    }
    for _ in 0..times {
        effects.push(ProgramEffect::CreateToken {
            definition: super::super::token_definition_value(registers, definition.index)?,
            creation_colors: None,
            creation_x: None,
            creation_toughness: None,
            controller: player_value(registers, controller.index)?,
            count: 1,
            attacking: crate::TokenAttack::Not,
            tapped: false,
        });
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::super::super::{RuntimeValue, evaluate};
    use super::{CoreActionEffect, ProgramEffect};
    use crate::test_queries::NoQueries;
    use std::collections::BTreeSet;
    use vizier_content_magic::TokenDefId;
    use vizier_core::PlayerId;
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, RulesetBuilder,
        ValueType,
    };

    pub fn creation_preserves_definition_controller_and_zero_or_positive_counters() {
        let definition = Register::new(0, ValueType::Definition);
        let player = Register::new(1, ValueType::Player);
        let amount = Register::new(2, ValueType::Int);
        let program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![definition, player, amount],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CoreAction(ActionKind::Incubate),
                Capability::CreateTokenProposal,
                Capability::CounterChangeProposal,
            ]),
            operations: vec![
                Operation::ApplyAction {
                    kind: ActionKind::Incubate,
                    inputs: vec![definition, player, amount],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        let mut builder = RulesetBuilder::default();
        for capability in &program.required_capabilities {
            builder.provide_capability(*capability);
        }
        let ruleset = builder.freeze().expect("rules");
        let definition = TokenDefId::from_index(9);
        let controller = PlayerId(2);
        for amount in [0, 5, -3] {
            let result = evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::TokenDefinition(definition),
                    RuntimeValue::Player(controller),
                    RuntimeValue::Int(amount),
                ],
            );
            assert_eq!(
                result,
                Ok(vec![ProgramEffect::CoreAction(
                    CoreActionEffect::Incubate {
                        definition,
                        controller,
                        amount: amount.max(0),
                    }
                )])
            );
        }
        assert!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![
                    RuntimeValue::Int(9),
                    RuntimeValue::Player(controller),
                    RuntimeValue::Int(2),
                ]
            )
            .is_err(),
            "non-definition token substrates must fail closed"
        );
    }
}
