//! Canonical target-action programs shared by spell and ability lowering.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

pub(super) fn object_set_flag_action(
    kind: ActionKind,
    value: bool,
    maximum: u16,
    [targets, objects, flag]: [Register; 3],
) -> [Operation; 3] {
    [
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs: vec![targets],
            maximum,
        },
        Operation::ConstBool { out: flag, value },
        Operation::ApplyAction {
            kind,
            inputs: vec![objects, flag],
            continuation_slot: None,
            item_bound: maximum,
        },
    ]
}

pub(crate) fn target_action_program(action: ActionKind, kind: ProgramKind) -> Program {
    debug_assert_eq!(action.contract().inputs, &[ValueType::Target]);
    let target = Register::new(0, ValueType::Target);
    let mut required_capabilities =
        BTreeSet::from([Capability::TargetValidation, Capability::CoreAction(action)]);
    required_capabilities.extend(action.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn target_bool_action_program(
    action: ActionKind,
    value: bool,
    kind: ProgramKind,
) -> Program {
    debug_assert_eq!(
        action.contract().inputs,
        &[ValueType::Target, ValueType::Bool]
    );
    let target = Register::new(0, ValueType::Target);
    let boolean = Register::new(1, ValueType::Bool);
    let mut required_capabilities =
        BTreeSet::from([Capability::TargetValidation, Capability::CoreAction(action)]);
    required_capabilities.extend(action.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: boolean,
                value,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![target, boolean],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
