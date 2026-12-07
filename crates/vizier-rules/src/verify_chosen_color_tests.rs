//! The source-color query has one game-owned, read-only typed contract.
use super::{NativeRegistry, verify};
use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};
use std::collections::BTreeSet;

pub(super) fn chosen_color_query_requires_an_object_integer_and_state_capability() {
    let source = Register::new(0, ValueType::Object);
    let chosen = Register::new(1, ValueType::Int);
    let program: Program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: chosen,
                kind: QueryKind::ObjectChosenColor,
                inputs: vec![source],
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).expect("recorded color query");
    let mut missing_capability = program.clone();
    missing_capability.required_capabilities.clear();
    assert!(verify(&missing_capability, &NativeRegistry::default()).is_err());
    let mut wrong_source = program.clone();
    let player = Register::new(0, ValueType::Player);
    wrong_source.parameters = vec![player];
    wrong_source.operations[0] = Operation::Query {
        out: chosen,
        kind: QueryKind::ObjectChosenColor,
        inputs: vec![player],
    };
    assert!(verify(&wrong_source, &NativeRegistry::default()).is_err());
    let mut wrong_output = program;
    wrong_output.operations[0] = Operation::Query {
        out: Register::new(1, ValueType::Bool),
        kind: QueryKind::ObjectChosenColor,
        inputs: vec![source],
    };
    assert!(verify(&wrong_output, &NativeRegistry::default()).is_err());
}
