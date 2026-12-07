//! Return an enchanted object and its Auras at the source controller's upkeep.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let attached = Register::new(2, ValueType::Object);
    let policy = Register::new(3, ValueType::Int);
    let action = ActionKind::AuraReturn;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::Query {
                out: attached,
                kind: QueryKind::AttachedObject,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: policy,
                value: vizier_rules::AttachedAuraReturnKind::HostAndAllAurasToOwnerHands.tag(),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![attached, policy],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
