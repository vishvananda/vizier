//! An intervening controlled-creature power threshold.
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(threshold: i64) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let power = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::ConstInt {
                out: power,
                value: threshold,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
                inputs: vec![controller, power],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    }
}

#[must_use]
pub fn threshold(condition: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = condition.operations.first()? else {
        return None;
    };
    (*condition == program(*value)).then_some(*value)
}
