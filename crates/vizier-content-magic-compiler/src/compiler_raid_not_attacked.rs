use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

pub(super) fn condition_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let attacked = Register::new(1, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::PlayerAttackedThisTurn,
                inputs: vec![controller],
            },
            Operation::If {
                condition: attacked,
                then_operations: vec![Operation::Fail { code: 1 }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}
