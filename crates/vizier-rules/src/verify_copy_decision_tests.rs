use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

fn required(kind: ActionKind) -> BTreeSet<Capability> {
    BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::CoreAction(kind),
    ])
}

#[test]
fn copy_decision_actions_verify_exact_contracts() {
    let permanent_type = Register::new(0, ValueType::Int);
    let add_card_type = Register::new(1, ValueType::Int);
    let copy_colors = Register::new(2, ValueType::Bool);
    let retain_ability = Register::new(3, ValueType::Bool);
    let entry = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![permanent_type, add_card_type, copy_colors, retain_ability],
        captures: Vec::new(),
        required_capabilities: required(ActionKind::ChooseEntryCopy),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCopy,
                inputs: vec![permanent_type, add_card_type, copy_colors, retain_ability],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&entry, &NativeRegistry::default()).expect("typed entry-copy decision");

    let target = Register::new(0, ValueType::Target);
    let replace_colors = Register::new(1, ValueType::Bool);
    let colors = Register::new(2, ValueType::Int);
    let choose_targets = Register::new(3, ValueType::Bool);
    let spell = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, replace_colors, colors, choose_targets],
        captures: Vec::new(),
        required_capabilities: required(ActionKind::CopyTargetSpell),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CopyTargetSpell,
                inputs: vec![target, replace_colors, colors, choose_targets],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&spell, &NativeRegistry::default()).expect("typed spell-copy decision");

    let recopy_copy_colors = Register::new(1, ValueType::Bool);
    let retain_source_ability = Register::new(2, ValueType::Bool);
    let recopy = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, recopy_copy_colors, retain_source_ability],
        captures: Vec::new(),
        required_capabilities: required(ActionKind::MayBecomeCopyOfTarget),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayBecomeCopyOfTarget,
                inputs: vec![target, recopy_copy_colors, retain_source_ability],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&recopy, &NativeRegistry::default()).expect("typed recopy decision");

    for kind in [
        ActionKind::ChooseEntryCopy,
        ActionKind::CopyTargetSpell,
        ActionKind::MayBecomeCopyOfTarget,
    ] {
        let contract = kind.contract();
        assert_eq!(contract.visibility, ActionVisibility::Public);
        assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
        assert_eq!(
            contract.required_capabilities,
            &[Capability::CandidateSelection, Capability::PlayerDecision]
        );
    }
}
