//! Targeted entry half of a pair of linked zone-change triggers (CR 607.2a).
use vizier_rules::{
    ActionKind, Capability, LinkedExileProcedureKind, Operation, Program, ProgramKind, Register,
    ValueType,
};

#[must_use]
pub fn entry() -> Program {
    let target = Register::new(0, ValueType::Target);
    let mode = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: vec![],
        required_capabilities: [
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ManageLinkedExile),
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(LinkedExileProcedureKind::ExileLinkedTarget.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![target, mode],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
