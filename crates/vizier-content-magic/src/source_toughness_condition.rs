//! An intervening source-toughness bound, evaluated by the ordinary query VM.
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(maximum: i64) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let toughness = Register::new(2, ValueType::Int);
    let bound = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: toughness,
                kind: QueryKind::ObjectToughness,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: bound,
                value: maximum,
            },
            Operation::CompareInt {
                out: holds,
                left: toughness,
                right: bound,
                comparison: IntegerComparison::LessThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    }
}
