//! A nonmana activation trigger copies its observed stack ability, not its source permanent.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let count = Register::new(2, ValueType::Int);
    let kind = ActionKind::CopyStackObject;
    let mut required_capabilities =
        std::collections::BTreeSet::from([Capability::CoreAction(kind)]);
    required_capabilities.extend(kind.contract().required_capabilities.iter().copied());
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, source],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![source, count],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
