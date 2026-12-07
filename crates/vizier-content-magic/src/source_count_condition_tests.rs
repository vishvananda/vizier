use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, RestrictionKind};
fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let selector = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let minimum = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: vec![],
        required_capabilities: std::collections::BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: selector,
                value: CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards
                    .runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector],
            },
            Operation::ConstInt {
                out: minimum,
                value: 2,
            },
            Operation::CompareInt {
                out: holds,
                left: amount,
                right: minimum,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::EmitRestriction {
                    kind: RestrictionKind::SpellCantBeCountered,
                    inputs: vec![],
                }],
                else_operations: vec![],
            },
            Operation::Return,
        ],
    }
}
pub(crate) fn source_count_guard_refuses_wrong_operand_and_unknown_numeric_tag() {
    let valid = program();
    assert_eq!(decode_source_count_branch(&valid).unwrap().minimum, 2);
    assert_eq!(
        crate::decode_static_restriction(&valid).unwrap(),
        crate::StaticRestriction::SpellCantBeCountered
    );
    for index in [0, 1, 2, 3, 4] {
        let mut changed = valid.clone();
        match &mut changed.operations[index] {
            Operation::ConstInt { value, .. } => *value = -1,
            Operation::Query { inputs, .. } => inputs.reverse(),
            Operation::CompareInt { comparison, .. } => *comparison = IntegerComparison::Equal,
            Operation::If { condition, .. } => *condition = Register::new(9, ValueType::Bool),
            _ => unreachable!(),
        }
        assert!(decode_source_count_branch(&changed).is_none());
    }
}
