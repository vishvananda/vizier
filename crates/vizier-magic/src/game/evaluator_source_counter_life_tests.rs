use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{EvaluationError, RuntimeValue, evaluate, tests::NoQueries};

#[test]
fn retired_counter_life_action_is_not_executable() {
    let player = Register::new(0, ValueType::Player);
    let counter = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let life = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, counter, count, life],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayRemoveSourceCountersGainLife),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayRemoveSourceCountersGainLife,
                inputs: vec![player, counter, count, life],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("source-counter action ruleset");
    let player = PlayerId(3);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Int(4),
                RuntimeValue::Int(2),
                RuntimeValue::Int(5),
            ],
        ),
        Err(EvaluationError::UnsupportedAction(
            ActionKind::MayRemoveSourceCountersGainLife
        ))
    );
}
