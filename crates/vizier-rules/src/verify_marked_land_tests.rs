use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn marked_land_actions_verify_exact_operands_and_program_kinds() {
    let target = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let land_type = Register::new(2, ValueType::Int);
    let mark = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, counter, land_type],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::MarkLandWithCounteredBasicLandType,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MarkLandWithCounteredBasicLandType,
                inputs: vec![target, counter, land_type],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&mark, &NativeRegistry::default()).expect("typed countered land type");

    let cleanup = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![counter],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateMarkedLandCounterCleanup,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateMarkedLandCounterCleanup,
                inputs: vec![counter],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&cleanup, &NativeRegistry::default()).expect("typed marked-land cleanup");

    let mark_contract = ActionKind::MarkLandWithCounteredBasicLandType.contract();
    assert_eq!(
        mark_contract.inputs,
        &[ValueType::Target, ValueType::Int, ValueType::Int]
    );
    assert_eq!(mark_contract.visibility, ActionVisibility::Public);
    assert_eq!(mark_contract.suspension, ActionSuspension::Never);
    assert_eq!(
        mark_contract.allowed_program_kinds,
        &[ProgramKind::Resolution]
    );

    let cleanup_contract = ActionKind::CreateMarkedLandCounterCleanup.contract();
    assert_eq!(cleanup_contract.inputs, &[ValueType::Int]);
    assert_eq!(
        cleanup_contract.visibility,
        ActionVisibility::RulesAuthority
    );
    assert_eq!(cleanup_contract.suspension, ActionSuspension::Never);
    assert_eq!(
        cleanup_contract.allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
    assert_eq!(
        ActionKind::from_tag(58),
        Some(ActionKind::MarkLandWithCounteredBasicLandType)
    );
    assert_eq!(
        ActionKind::from_tag(59),
        Some(ActionKind::CreateMarkedLandCounterCleanup)
    );
}
