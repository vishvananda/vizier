use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    CONTINUATION_VERSION, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{EvaluationError, RuntimeValue, evaluate, evaluate_with_work_budget};

#[test]
fn unverified_program_is_not_evaluated() {
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![Operation::Return],
    };
    program.version += 1;
    let ruleset = RulesetBuilder::default().freeze().expect("ruleset");

    assert_eq!(
        evaluate(&NoQueries, &ruleset, &program, Vec::new()),
        Err(EvaluationError::ProgramVerification)
    );
}

#[test]
fn hostile_length_iteration_exhausts_runtime_work_budget() {
    let collection = Register::new(0, ValueType::PlayerSet);
    let item = Register::new(1, ValueType::Player);
    let scratch = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![collection],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ForEach {
                collection,
                item,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ConstInt {
                    out: scratch,
                    value: 0,
                }],
            },
            Operation::Return,
        ],
    };
    let ruleset = RulesetBuilder::default().freeze().expect("ruleset");
    ruleset.verify(&program).expect("verified hostile program");
    let values = (0..MAXIMUM_BOUNDED_ITEMS)
        .map(|index| PlayerId(u32::from(index) + 1))
        .collect();

    assert_eq!(
        evaluate_with_work_budget(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::PlayerSet(values)],
            8,
        ),
        Err(EvaluationError::WorkBudgetExhausted {
            required: 1,
            remaining: 0,
        })
    );
}
