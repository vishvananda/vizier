use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn singular_discard_hand_verifies_an_explicit_player() {
    let player = Register::new(0, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::DiscardHand)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed singular discard-hand action");
    let contract = ActionKind::DiscardHand.contract();
    assert_eq!(contract.inputs, &[ValueType::Player]);
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(
        contract.allowed_program_kinds,
        &[ProgramKind::Resolution, ProgramKind::TriggerResolution]
    );
    let mut triggered = program.clone();
    triggered.kind = ProgramKind::TriggerResolution;
    verify(&triggered, &NativeRegistry::default()).expect("typed triggered discard-hand action");
    triggered.kind = ProgramKind::ContinuousContribution;
    assert!(verify(&triggered, &NativeRegistry::default()).is_err());
}
