use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn public_object_decision_actions_verify_exact_contracts() {
    crate::exclusive_designation_action_contract::tests::public_designation_taking_requires_its_capability_and_typed_inputs();
    crate::clash_action_contract::tests::strict_comparison_and_missing_cards_determine_the_winner();
    let target = Register::new(0, ValueType::Target);
    let domain = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, domain],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseTextWordSubstitution),
            Capability::CoreAction(ActionKind::ChooseTappedState),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChooseTextWordSubstitution,
                inputs: vec![target, domain],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseTappedState,
                inputs: vec![target],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed public object decisions");
    assert_eq!(
        ActionKind::ChooseTextWordSubstitution.contract().inputs,
        &[ValueType::Target, ValueType::Int]
    );
    assert_eq!(
        ActionKind::ChooseTappedState.contract().inputs,
        &[ValueType::Target]
    );
    for kind in [
        ActionKind::ChooseTextWordSubstitution,
        ActionKind::ChooseTappedState,
    ] {
        assert_eq!(kind.contract().visibility, ActionVisibility::Public);
        assert_eq!(
            kind.contract().suspension,
            ActionSuspension::TypedContinuation
        );
        assert_eq!(
            kind.contract().required_capabilities,
            &[Capability::PlayerDecision]
        );
    }
}
