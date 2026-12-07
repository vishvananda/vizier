use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};
use crate::state::TargetRef;

#[test]
fn destruction_count_damage_action_preserves_targets_and_bound() {
    let targets_register = Register::new(0, ValueType::TargetSet);
    let action = ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount;
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(action)]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![targets_register],
                continuation_slot: None,
                item_bound: 4,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(action));
    let ruleset = ruleset.freeze().expect("destruction-count damage ruleset");
    let targets = vec![
        TargetRef::Player(PlayerId(1)),
        TargetRef::Player(PlayerId(2)),
    ];

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::TargetSet(targets.clone())],
        ),
        Ok(vec![
            ProgramEffect::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount {
                targets,
                maximum: 4,
            },
        ])
    );
}
