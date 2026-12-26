use std::collections::BTreeSet;

use vizier_content_magic::TextWordDomain;
use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn public_object_decision_actions_emit_typed_effects() {
    super::action::attacking_copy::tests::copy_operands_preserve_source_definition_and_excluded_defender();
    let target = Register::new(0, ValueType::Target);
    let domain = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseTextWordSubstitution),
            Capability::CoreAction(ActionKind::ChooseTappedState),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: domain,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseTextWordSubstitution,
                inputs: vec![target, domain],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseTappedState,
                inputs: vec![target],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        ruleset.provide_capability(*capability);
    }
    let ruleset = ruleset.freeze().expect("ruleset");
    let object = ObjectId::from_parts(15, 1);
    let target_value = TargetRef::Object(object);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(target_value.clone())],
        ),
        Ok(vec![
            ProgramEffect::ChangeTextWords {
                until_end_of_turn: false,
                target: target_value.clone(),
                domain: TextWordDomain::Color,
            },
            ProgramEffect::ChooseTappedState {
                target: target_value,
            },
        ])
    );
}
