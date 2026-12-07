use crate::{
    Capability, NativeRegistry, Operation, Program, ProgramKind, QueryKind, Register,
    RestrictionKind, ValueType, VerificationErrorKind, verify,
};

pub(super) fn player_attack_history_requires_a_player_bool_and_state_query_capability() {
    let player = Register::new(0, ValueType::Player);
    let attacked = Register::new(1, ValueType::Bool);
    let program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::PlayerAttackedThisTurn,
                inputs: vec![player],
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).expect("typed history query");
    assert_eq!(QueryKind::PlayerAttackedThisTurn.tag(), 57);
    assert_eq!(
        RestrictionKind::SelfSpellCostReductionIfControllerAttacked.tag(),
        98
    );
    let mut missing = program.clone();
    missing.required_capabilities.clear();
    assert_eq!(
        verify(&missing, &NativeRegistry::default())
            .expect_err("capability required")
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
    for (input_type, output_type) in [
        (ValueType::Object, ValueType::Bool),
        (ValueType::Player, ValueType::Int),
    ] {
        let input = Register::new(0, input_type);
        let out = Register::new(1, output_type);
        let wrong = Program {
            parameters: vec![input],
            operations: vec![
                Operation::Query {
                    out,
                    kind: QueryKind::PlayerAttackedThisTurn,
                    inputs: vec![input],
                },
                Operation::Return,
            ],
            ..program.clone()
        };
        assert_eq!(
            verify(&wrong, &NativeRegistry::default())
                .expect_err("typed contract")
                .kind,
            if input_type == ValueType::Object {
                VerificationErrorKind::RegisterTypeMismatch
            } else {
                VerificationErrorKind::OutputTypeMismatch
            }
        );
    }
}
