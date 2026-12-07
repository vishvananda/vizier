use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType,
    verify,
};

#[test]
fn target_player_mana_actions_verify_exact_contracts() {
    let target = Register::new(0, ValueType::Target);
    let mana_ability_only = Register::new(1, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, mana_ability_only],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::TapLandsControlledByTargetPlayer),
            Capability::CoreAction(ActionKind::EmptyTargetPlayerManaPool),
        ]),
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

    verify(&program, &NativeRegistry::default()).expect("typed target-player mana actions");
    assert_eq!(
        ActionKind::TapLandsControlledByTargetPlayer
            .contract()
            .inputs,
        &[ValueType::Target, ValueType::Bool]
    );
    assert_eq!(
        ActionKind::EmptyTargetPlayerManaPool.contract().inputs,
        &[ValueType::Target]
    );
    for kind in [
        ActionKind::TapLandsControlledByTargetPlayer,
        ActionKind::EmptyTargetPlayerManaPool,
    ] {
        assert_eq!(kind.contract().visibility, ActionVisibility::Public);
        assert_eq!(kind.contract().suspension, ActionSuspension::Never);
        assert!(kind.contract().required_capabilities.is_empty());
    }
}
