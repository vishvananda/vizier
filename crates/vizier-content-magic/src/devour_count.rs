//! The number of permanents that devour sacrificed as this one entered
//! (rule 702.82c).

/// The integer slot of the permanent that holds the number.
pub const SLOT: u16 = u16::MAX - 6;

/// The static condition for a source that devoured at least one permanent.
/// The source's retained entry occurrence, not its current counters, is read.
/// A missing record defaults to zero. The compiler may attach this program as
/// the condition of a static contribution through `PermanentSetQuantifier::Program`.
#[must_use]
pub fn positive_source_guard() -> vizier_rules::Program {
    use vizier_rules::{
        CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation, Program,
        ProgramKind, QueryKind, Register, ValueType,
    };
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let slot = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    let positive = Register::new(5, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::ConstInt {
                out: slot,
                value: i64::from(SLOT),
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectStoredInteger,
                inputs: vec![source, slot, zero],
            },
            Operation::CompareInt {
                out: positive,
                left: count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: positive,
                then_operations: Vec::new(),
                else_operations: vec![Operation::Fail { code: 1 }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{Operation, QueryKind, Register, ValueType};

    #[test]
    fn static_guard_admits_only_the_declared_devour_read() {
        let program = positive_source_guard();
        assert!(crate::guards_static_ability(&program));
        assert!(!crate::reads_before_type_layer(&program));
        for (index, value) in [(0, i64::from(SLOT) - 1), (1, 1)] {
            let mut changed = program.clone();
            let Operation::ConstInt { value: actual, .. } = &mut changed.operations[index] else {
                panic!("guard constant");
            };
            *actual = value;
            assert!(!crate::guards_static_ability(&changed));
        }
        let mut changed = program.clone();
        let Operation::Query { inputs, .. } = &mut changed.operations[2] else {
            panic!("guard query");
        };
        inputs[0] = Register::new(7, ValueType::Object);
        assert!(!crate::guards_static_ability(&changed));
        let mut changed = program.clone();
        let Operation::Query { kind, .. } = &mut changed.operations[2] else {
            panic!("guard query");
        };
        *kind = QueryKind::ObjectCharacteristicCount;
        assert!(!crate::guards_static_ability(&changed));
    }
}
