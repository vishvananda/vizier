use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn target_player_mana_actions_preserve_independent_policies() {
    super::phase_mana_tests::assert_phase_mana_contract();
    let target = Register::new(0, ValueType::Target);
    let mana_ability_only = Register::new(1, ValueType::Bool);
    let actions = [
        ActionKind::TapLandsControlledByTargetPlayer,
        ActionKind::EmptyTargetPlayerManaPool,
    ];
    let mut builder = RulesetBuilder::default();
    for action in actions {
        builder.provide_capability(Capability::CoreAction(action));
    }
    let ruleset = builder.freeze().expect("target-player mana ruleset");
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, mana_ability_only],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from(actions.map(Capability::CoreAction)),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::TapLandsControlledByTargetPlayer,
                inputs: vec![target, mana_ability_only],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::EmptyTargetPlayerManaPool,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let player = PlayerId(2);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(TargetRef::Player(player)),
                RuntimeValue::Bool(false),
            ],
        ),
        Ok(vec![
            ProgramEffect::TapLandsControlledByTargetPlayer {
                target: TargetRef::Player(player),
                mana_ability_only: false,
            },
            ProgramEffect::EmptyTargetPlayerManaPool {
                target: TargetRef::Player(player),
            },
        ])
    );
}
