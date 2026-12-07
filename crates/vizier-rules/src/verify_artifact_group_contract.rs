//! A resolved name-group win has explicit player and threshold operands.
use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program,
    ProgramKind, Register, ValueType, verify,
};
use std::collections::BTreeSet;

pub(super) fn assert_contract() {
    let action = ActionKind::WinIfArtifactNameGroupAtLeast;
    assert_eq!(action.tag(), 251);
    assert_eq!(ActionKind::from_tag(251), Some(action));
    let inputs = vec![
        Register::new(0, ValueType::Player),
        Register::new(1, ValueType::Int),
    ];
    assert_eq!(
        action.contract().inputs,
        &[ValueType::Player, ValueType::Int]
    );
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: inputs.clone(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(action),
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).unwrap();
    let valid = program.clone();
    program
        .required_capabilities
        .remove(&Capability::StateQuery);
    assert!(verify(&program, &NativeRegistry::default()).is_err());
    program = valid.clone();
    program.kind = ProgramKind::Resolution;
    assert!(verify(&program, &NativeRegistry::default()).is_err());
    program = valid;
    let Operation::ApplyAction { inputs, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    inputs.swap(0, 1);
    assert!(verify(&program, &NativeRegistry::default()).is_err());
}
