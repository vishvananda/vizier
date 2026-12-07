use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn forced_land_mana_transfer_verifies_target_continuation_and_bound() {
    let target = Register::new(0, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ForceLandManaAbilitiesAndTransferPool),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ForceLandManaAbilitiesAndTransferPool,
                inputs: vec![target],
                continuation_slot: Some(0),
                item_bound: 8,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed forced mana transfer");
    let contract = ActionKind::ForceLandManaAbilitiesAndTransferPool.contract();
    assert_eq!(contract.inputs, &[ValueType::Target]);
    assert_eq!(contract.visibility, ActionVisibility::RulesAuthority);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
    assert_eq!(
        ActionKind::from_tag(57),
        Some(ActionKind::ForceLandManaAbilitiesAndTransferPool)
    );
}
