use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

/// Damage from the triggering incarnation to its fixed ability controller.
#[must_use]
pub fn source_control_damage_program(damage: i64) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let acquired = Register::new(2, ValueType::Bool);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]),
        operations: vec![
            Operation::Query {
                out: acquired,
                kind: QueryKind::ObjectAcquiredByThisTurn,
                inputs: vec![source, controller],
            },
            Operation::If {
                condition: acquired,
                then_operations: Vec::new(),
                else_operations: vec![
                    Operation::ConstInt {
                        out: amount,
                        value: damage,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![controller, amount],
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn damage_amount(program: &Program) -> Option<i64> {
    let [
        _,
        Operation::If {
            else_operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ConstInt { value, .. },
        Operation::ProposeEvent { .. },
    ] = else_operations.as_slice()
    else {
        return None;
    };
    (*value > 0 && source_control_damage_program(*value) == *program).then_some(*value)
}

/// The source attacks test accepts the exact triggering incarnation in LKI.
#[must_use]
pub fn source_did_not_attack_condition() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let attacked = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs: vec![source],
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
