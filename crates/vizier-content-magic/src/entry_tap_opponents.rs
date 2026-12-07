//! Typed entry replacement for a minimum number of active opponents.

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryTapException {
    AnyPlayerLifeAtMost(i64),
    OpponentsAtLeast(u16),
    ControlledPermanentThreshold(crate::EntryPermanentThreshold),
}

/// The caller binds the controller from the incoming zone-change request.
#[must_use]
pub fn enters_tapped_unless_opponents_program(minimum: u16) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let satisfied = Register::new(3, ValueType::Bool);
    let tapped = Register::new(4, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: i64::from(minimum),
            },
            Operation::Query {
                out: satisfied,
                kind: QueryKind::OpponentsAtLeast,
                inputs: vec![controller, count],
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::If {
                condition: satisfied,
                then_operations: Vec::new(),
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    inputs: vec![incoming, tapped],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decode(program: &Program) -> Option<u16> {
    let [
        Operation::ConstInt { value, .. },
        Operation::Query {
            kind: QueryKind::OpponentsAtLeast,
            ..
        },
        ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let minimum = u16::try_from(*value).ok().filter(|minimum| *minimum > 0)?;
    (enters_tapped_unless_opponents_program(minimum) == *program).then_some(minimum)
}
