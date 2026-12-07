use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn destruction_count_damage_action_verifies_typed_targets_and_bound() {
    let targets = Register::new(0, ValueType::TargetSet);
    let action = ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount;
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(action)]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![targets],
                continuation_slot: None,
                item_bound: 4,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed destruction-count damage action");

    let contract = action.contract();
    assert_eq!(contract.inputs, &[ValueType::TargetSet]);
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
    assert_eq!(ActionKind::from_tag(60), Some(action));
}
