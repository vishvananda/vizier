use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, SelectorKind, ValueType, verify,
};

#[test]
fn filtered_selection_action_verifies() {
    let player = Register::new(0, ValueType::Player);
    let candidates = Register::new(1, ValueType::ObjectSet);
    let count = Register::new(2, ValueType::Int);
    let nontokens = Register::new(3, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, candidates, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ObjectSelection),
        ]),
        operations: vec![
            Operation::Select {
                out: nontokens,
                selector: SelectorKind::ObjectsInSetWithoutTokens,
                inputs: vec![candidates],
                maximum: 32,
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs: vec![player, nontokens, count],
                continuation_slot: Some(0),
                item_bound: 32,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed filtered selection action");
    let contract = ActionKind::ObjectSelection.contract();
    assert_eq!(
        contract.inputs,
        &[ValueType::Player, ValueType::ObjectSet, ValueType::Int]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert!(matches!(
        contract.suspension,
        ActionSuspension::TypedContinuationWithCaptures(_)
    ));
    assert_eq!(
        SelectorKind::from_tag(12),
        Some(SelectorKind::ObjectsInSetWithoutTokens)
    );
    assert_eq!(ActionKind::from_tag(49), None);
}
