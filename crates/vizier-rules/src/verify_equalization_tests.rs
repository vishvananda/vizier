use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, SelectorKind, ValueType, verify,
};

#[test]
fn resource_equalization_verifies_explicit_players_and_bound() {
    let players = Register::new(0, ValueType::PlayerSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::EqualizeLandHandCreatureCounts),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 1_024,
            },
            Operation::ApplyAction {
                kind: ActionKind::EqualizeLandHandCreatureCounts,
                inputs: vec![players],
                continuation_slot: Some(0),
                item_bound: 1_024,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed resource equalization");
    let contract = ActionKind::EqualizeLandHandCreatureCounts.contract();
    assert_eq!(contract.inputs, &[ValueType::PlayerSet]);
    assert_eq!(contract.visibility, ActionVisibility::ControllerPrivate);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
    assert_eq!(
        ActionKind::from_tag(56),
        Some(ActionKind::EqualizeLandHandCreatureCounts)
    );
}
