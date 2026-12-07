use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison,
    NativeRegistry, Operation, Program, ProgramKind, QueryKind, Register, ValueType, verify,
};

#[test]
fn ordered_source_condition_and_optional_move_are_typed() {
    let source = Register::new(0, ValueType::Target);
    let mask = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let minimum = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    let condition = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: 1,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectsAboveSourceByCardTypeCount,
                inputs: vec![source, mask],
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
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    };
    verify(&condition, &NativeRegistry::default()).expect("source-relative trigger condition");

    let player = Register::new(0, ValueType::Player);
    let object = Register::new(1, ValueType::Target);
    let destination = Register::new(2, ValueType::Region);
    let move_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, object, destination],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs: vec![player, object, destination, player],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    verify(&move_program, &NativeRegistry::default()).expect("optional object move");
    assert_eq!(
        ActionKind::MayMoveObject.contract().suspension,
        ActionSuspension::TypedContinuation
    );
}
