use super::*;
use vizier_rules::{ActionKind, Capability, Register};

pub(crate) fn entry_guard_refuses_wrong_color_threshold_and_counter_wiring() {
    let incoming = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let quantity = Register::new(2, ValueType::Int);
    let color = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    let minimum = Register::new(5, ValueType::Int);
    let holds = Register::new(6, ValueType::Bool);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::PutEntryCounters),
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: color,
                value: i64::from(ManaColor::Blue.runtime_bit()),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::SpellManaSpent,
                inputs: vec![color],
            },
            Operation::ConstInt {
                out: minimum,
                value: 3,
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: minimum,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![
                    Operation::ConstInt {
                        out: counter,
                        value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
                    },
                    Operation::ConstInt {
                        out: quantity,
                        value: 2,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::PutEntryCounters,
                        inputs: vec![incoming, counter, quantity],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        decode_entry(&program).unwrap(),
        Some(StaticOperation::EntersWithManaSpentCounters {
            counter: crate::CounterKind::PlusOnePlusOne,
            count: 2,
            color: Some(ManaColor::Blue),
            minimum: 3
        })
    );
    for value in [0, 3, 32, -1] {
        let mut mutant = program.clone();
        mutant.operations[0] = Operation::ConstInt { out: color, value };
        assert_eq!(guard(&mutant.operations).is_some(), value == 0);
    }
    let mut mutant = program.clone();
    mutant.operations[2] = Operation::ConstInt {
        out: minimum,
        value: -1,
    };
    assert!(guard(&mutant.operations).is_none());
    mutant = program.clone();
    mutant.operations[3] = Operation::CompareInt {
        out: holds,
        left: minimum,
        right: count,
        comparison: IntegerComparison::GreaterThanOrEqual,
    };
    assert!(guard(&mutant.operations).is_none());
    mutant = program.clone();
    let Operation::If {
        then_operations, ..
    } = &mut mutant.operations[4]
    else {
        unreachable!();
    };
    let Operation::ApplyAction { inputs, .. } = &mut then_operations[2] else {
        unreachable!();
    };
    inputs[2] = counter;
    assert!(decode_entry(&mutant).is_err());
}
