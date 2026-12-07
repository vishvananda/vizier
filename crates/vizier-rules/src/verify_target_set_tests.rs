use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, NativeRegistry, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, Register, SelectorKind, ValueType, verify,
};

#[test]
fn object_set_size_verifies_exact_types_and_constant_work() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let count = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ActivatedCost,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::Return,
        ],
    };
    let report = verify(&program, &NativeRegistry::default()).expect("object-set size");
    assert_eq!(
        report.worst_case_work,
        crate::work_price::QUERY + crate::work_price::TERMINATOR
    );
    assert_eq!(report.register_count, 2);
    for wrong_type in [ValueType::TargetSet, ValueType::Object, ValueType::Int] {
        let mut invalid = program.clone();
        let wrong = Register::new(0, wrong_type);
        invalid.parameters = vec![wrong];
        invalid.operations[0] = Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![wrong],
        };
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    }
    let mut invalid = program.clone();
    invalid.operations[0] = Operation::Query {
        out: Register::new(1, ValueType::Bool),
        kind: QueryKind::ObjectSetSize,
        inputs: vec![objects],
    };
    assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    invalid = program;
    invalid.version -= 1;
    assert!(verify(&invalid, &NativeRegistry::default()).is_err());
}

#[test]
fn selected_target_sets_verify_counting_and_bounded_iteration() {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let count = Register::new(2, ValueType::Int);
    let target = Register::new(3, ValueType::Target);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: 4,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::TargetSetSize,
                inputs: vec![targets],
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 4,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                }],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed selected-target set program");
}
