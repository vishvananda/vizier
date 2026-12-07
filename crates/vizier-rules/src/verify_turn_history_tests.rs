use std::collections::BTreeSet;

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, NativeRegistry,
    Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
    VerificationErrorKind, verify,
};

#[test]
fn object_attacked_this_turn_query_verifies_exact_contract() {
    let object = Register::new(0, ValueType::Object);
    let attacked = Register::new(1, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs: vec![object],
            },
            Operation::If {
                condition: attacked,
                then_operations: vec![Operation::Return],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed turn-history query");

    let mut missing_capability = program.clone();
    missing_capability
        .required_capabilities
        .remove(&Capability::StateQuery);
    assert_eq!(
        verify(&missing_capability, &NativeRegistry::default())
            .expect_err("turn history requires the state-query capability")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );

    let wrong_object_type = Register::new(0, ValueType::Target);
    let wrong_inputs = Program {
        parameters: vec![wrong_object_type],
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs: vec![wrong_object_type],
            },
            Operation::Return,
        ],
        ..program
    };
    assert_eq!(
        verify(&wrong_inputs, &NativeRegistry::default())
            .expect_err("turn history requires an object reference")
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}

#[test]
fn attack_requirement_foundation_verifies_explicit_contracts() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let object = Register::new(1, ValueType::Object);
    let active = Register::new(2, ValueType::Player);
    let controlled = Register::new(3, ValueType::ObjectSet);
    let continuous = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let duration = Register::new(6, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::Query {
                out: active,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![objects, active],
                maximum: 8,
            },
            Operation::Query {
                out: continuous,
                kind: QueryKind::ObjectContinuouslyControlledBySinceTurnStart,
                inputs: vec![object, active],
            },
            Operation::AsTarget {
                out: target,
                input: active,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ConstCapturedRule {
                out: Register::new(7, ValueType::CapturedRule),
                value: crate::CapturedRuleKind::AttackIfAble,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![Register::new(7, ValueType::CapturedRule), target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed attack-requirement foundation");

    let mut missing_action = program;
    missing_action
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::CreateRuleEffect));
    assert_eq!(
        verify(&missing_action, &NativeRegistry::default())
            .expect_err("attack requirements require their core-action capability")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
}

#[test]
fn subtype_object_set_filters_verify_typed_operands() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let subtype = Register::new(1, ValueType::Subtype);
    let selected = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![objects],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::ConstSubtype {
                out: subtype,
                value: "Wall".to_owned(),
            },
            Operation::Select {
                out: selected,
                selector: SelectorKind::ObjectsInSetWithoutSubtype,
                inputs: vec![objects, subtype],
                maximum: 8,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed subtype selection");

    let mut empty_subtype = program;
    let Operation::ConstSubtype { value, .. } = &mut empty_subtype.operations[0] else {
        panic!("subtype constant")
    };
    value.clear();
    assert_eq!(
        verify(&empty_subtype, &NativeRegistry::default())
            .expect_err("empty subtype must fail closed")
            .kind,
        VerificationErrorKind::InvalidSemanticValue
    );
}
