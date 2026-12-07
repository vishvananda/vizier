use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType, VerificationErrorKind, verify,
};

#[test]
fn ability_activation_count_query_verifies_exact_contract() {
    let object = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let count = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::AbilityActivationsThisTurn,
                inputs: vec![object, ability],
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed activation-count query");

    let mut missing_capability = program.clone();
    missing_capability
        .required_capabilities
        .remove(&Capability::StateQuery);
    assert_eq!(
        verify(&missing_capability, &NativeRegistry::default())
            .expect_err("activation count requires the state-query capability")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );

    let wrong_ability_type = Register::new(1, ValueType::Player);
    let wrong_inputs = Program {
        parameters: vec![object, wrong_ability_type],
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::AbilityActivationsThisTurn,
                inputs: vec![object, wrong_ability_type],
            },
            Operation::Return,
        ],
        ..program
    };
    assert_eq!(
        verify(&wrong_inputs, &NativeRegistry::default())
            .expect_err("activation count requires an ability definition")
            .kind,
        VerificationErrorKind::RegisterTypeMismatch
    );
}
