//! Raid is an ability word, not an intrinsic keyword. Its condition belongs
//! to the controller's declaration history, independent of the source creature.

use vizier_rules::{Operation, Program, ProgramKind, QueryKind, Register, ValueType};

pub(super) fn condition_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let attacked = Register::new(1, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [vizier_rules::Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::PlayerAttackedThisTurn,
                inputs: vec![controller],
            },
            Operation::If {
                condition: attacked,
                then_operations: Vec::new(),
                else_operations: vec![Operation::Fail { code: 1 }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_raid_tests.rs"]
pub(crate) mod tests;
