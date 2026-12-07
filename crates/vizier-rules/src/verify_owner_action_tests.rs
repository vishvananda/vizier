use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn object_owner_change_verifies_explicit_target_and_player_operands() {
    let target = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, owner],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ChangeObjectOwner,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChangeObjectOwner,
                inputs: vec![target, owner],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed object-owner change");
    let contract = ActionKind::ChangeObjectOwner.contract();
    assert_eq!(contract.inputs, &[ValueType::Target, ValueType::Player]);
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
}
