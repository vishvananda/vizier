use std::collections::BTreeSet;

use super::*;
use crate::{
    ActionKind, Capability, ContributionKind, NativeSignature, NativeSuspension, NativeVisibility,
    ProgramIr, ProgramKind, QueryContract, QueryKind, Register, ValueType, VerificationErrorKind,
    verify,
};

fn program<Q>(operations: Vec<Operation<Q>>) -> ProgramIr<Q> {
    ProgramIr {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Query(u64);
impl ProgramQuery for Query {
    fn contract(self) -> QueryContract {
        QueryContract {
            inputs: &[],
            output: ValueType::Bool,
            capability: None,
            maximum_additional_work: self.0,
        }
    }
}

#[test]
fn game_query_prices_match_verification_and_refuse_overflow() {
    let registry = NativeRegistryIr::default();
    for extra in [0, 17, 100_000] {
        let op: Operation<Query> = Operation::Query {
            out: Register::new(0, ValueType::Bool),
            kind: Query(extra),
            inputs: vec![],
        };
        let price = operation(&registry, &op).unwrap();
        assert_eq!(price, extra + 2);
        let report = verify(&program(vec![op, Operation::Return]), &registry).unwrap();
        assert_eq!(report.worst_case_work, price + 1);
    }
    let op: Operation<Query> = Operation::Query {
        out: Register::new(0, ValueType::Bool),
        kind: Query(u64::MAX),
        inputs: vec![],
    };
    assert_eq!(operation(&registry, &op), Err(Error::Overflow));
    assert_eq!(
        verify(&program(vec![op, Operation::Return]), &registry)
            .unwrap_err()
            .kind,
        VerificationErrorKind::WorkOverflow,
    );
}

fn signature(base_work: u64, per_item_work: u64) -> NativeSignature {
    NativeSignature {
        inputs: vec![],
        output: None,
        capability: Capability::NativeMechanic(7),
        required_capabilities: BTreeSet::new(),
        semantic_version: 1,
        provenance: "work-price-test".into(),
        allowed_program_kinds: [ProgramKind::Resolution].into(),
        allowed_queries: BTreeSet::new(),
        allowed_proposals: BTreeSet::new(),
        visibility: NativeVisibility::PublicOnly,
        suspension: NativeSuspension::Never,
        base_work,
        per_item_work,
        codec_version: crate::CONTINUATION_VERSION,
    }
}

#[test]
fn native_prices_use_the_registered_signature_and_preserve_refusals() {
    let op: Operation<QueryKind> = Operation::NativeCall {
        operation_id: 7,
        inputs: vec![],
        output: None,
        item_bound: 3,
    };
    assert_eq!(
        operation(&NativeRegistryIr::default(), &op),
        Err(Error::UnknownNative(7))
    );
    for (base, per_item, expected) in [
        (5, 7, Ok(26)),
        (0, u64::MAX, Err(Error::Overflow)),
        (u64::MAX, 1, Err(Error::Overflow)),
    ] {
        let mut registry = NativeRegistryIr::default();
        registry.register(7, signature(base, per_item)).unwrap();
        assert_eq!(operation(&registry, &op), expected);
        let mut p = program(vec![op.clone(), Operation::Return]);
        p.required_capabilities
            .insert(Capability::NativeMechanic(7));
        let report = verify(&p, &registry);
        match expected {
            Ok(price) => assert_eq!(report.unwrap().worst_case_work, price + 1),
            Err(_) => assert_eq!(
                report.unwrap_err().kind,
                VerificationErrorKind::WorkOverflow
            ),
        }
    }
    assert_eq!(bounded(u64::MAX, 0, u16::MAX), Some(u64::MAX));
}

#[test]
fn structured_instruction_prices_exclude_the_separately_executed_body() {
    let condition = Register::new(0, ValueType::Bool);
    let p = program::<QueryKind>(vec![
        Operation::ConstBool {
            out: condition,
            value: true,
        },
        Operation::If {
            condition,
            then_operations: vec![
                Operation::ConstInt {
                    out: Register::new(1, ValueType::Int),
                    value: 5,
                },
                Operation::ConstInt {
                    out: Register::new(2, ValueType::Int),
                    value: 8,
                },
            ],
            else_operations: vec![Operation::ConstInt {
                out: Register::new(1, ValueType::Int),
                value: 9,
            }],
        },
        Operation::Return,
    ]);
    let registry = NativeRegistryIr::default();
    assert_eq!(verify(&p, &registry).unwrap().worst_case_work, 5);
    let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &p.operations[1]
    else {
        unreachable!()
    };
    let shell: u64 = p
        .operations
        .iter()
        .map(|op| operation(&registry, op).unwrap())
        .sum();
    assert_eq!(shell, 3);
    for (body, total) in [(then_operations, 5), (else_operations, 4)] {
        assert_eq!(
            shell
                + body
                    .iter()
                    .map(|op| operation(&registry, op).unwrap())
                    .sum::<u64>(),
            total
        );
    }
    let batch = Operation::<QueryKind, ActionKind, ContributionKind>::Simultaneous {
        maximum: 7,
        operations: vec![],
    };
    assert_eq!(operation(&registry, &batch), Ok(8));
}

#[test]
fn branch_work_overflow_is_refused_and_the_exact_limit_remains_admissible() {
    let condition = Register::new(0, ValueType::Bool);
    for expensive_then in [false, true] {
        for extra in [u64::MAX - 4, u64::MAX - 3, u64::MAX - 2] {
            let body = vec![Operation::Query {
                out: Register::new(1, ValueType::Bool),
                kind: Query(extra),
                inputs: vec![],
            }];
            let (then_operations, else_operations) = if expensive_then {
                (body, vec![])
            } else {
                (vec![], body)
            };
            let mut p = program(vec![
                Operation::If {
                    condition,
                    then_operations,
                    else_operations,
                },
                Operation::Return,
            ]);
            p.parameters.push(condition);
            let result = verify(&p, &NativeRegistryIr::default());
            if extra == u64::MAX - 4 {
                assert_eq!(result.unwrap().worst_case_work, u64::MAX);
            } else {
                assert_eq!(
                    result.unwrap_err().kind,
                    VerificationErrorKind::WorkOverflow
                );
            }
        }
    }
}
