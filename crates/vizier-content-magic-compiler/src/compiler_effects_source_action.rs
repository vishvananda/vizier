use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn source_bool_action_program(
    action: ActionKind,
    value: bool,
    kind: ProgramKind,
) -> Program {
    debug_assert_eq!(
        action.contract().inputs,
        &[ValueType::Target, ValueType::Bool]
    );
    let source = Register::new(0, ValueType::Target);
    let boolean = Register::new(1, ValueType::Bool);
    let mut required_capabilities =
        BTreeSet::from([Capability::TargetValidation, Capability::CoreAction(action)]);
    required_capabilities.extend(action.contract().required_capabilities.iter().copied());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                // A resolving ability still acts on its source when its
                // controller has changed or departed since it triggered.
                // Source-directed effects require a live incarnation, not
                // continuing control by the captured ability controller.
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ConstBool {
                out: boolean,
                value,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![source, boolean],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
