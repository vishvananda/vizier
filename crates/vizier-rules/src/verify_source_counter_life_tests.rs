use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn optional_source_counter_life_action_verifies_explicit_operands() {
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

    verify(&program, &NativeRegistry::default()).expect("typed optional source-counter action");
    let contract = ActionKind::MayRemoveSourceCountersGainLife.contract();
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::ControllerPrivate);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(
        contract.allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
}
