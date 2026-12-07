//! Backup's typed resolution: counters on any creature and printed grants on another.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

#[must_use]
pub fn target_capture() -> CaptureSpec {
    CaptureSpec {
        tag: 0,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }
}

#[must_use]
pub fn resolution_program(amount: i64, grants: bool) -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let ability = Register::new(2, ValueType::Ability);
    let count = Register::new(3, ValueType::Int);
    let has_grants = Register::new(4, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, target, ability],
        captures: vec![target_capture()],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::Backup),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: count,
                value: amount,
            },
            Operation::ConstBool {
                out: has_grants,
                value: grants,
            },
            Operation::ApplyAction {
                kind: ActionKind::Backup,
                inputs: vec![source, target, ability, count, has_grants],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode_resolution(program: &Program) -> Option<(i64, bool)> {
    let [
        _,
        Operation::ConstInt { value: amount, .. },
        Operation::ConstBool { value: grants, .. },
        _,
        _,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (*amount >= 0 && *program == resolution_program(*amount, *grants)).then_some((*amount, *grants))
}
