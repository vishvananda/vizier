use super::*;

pub(crate) fn power_threshold_query_requires_player_threshold_and_state_capability() {
    let player = Register::new(0, ValueType::Player);
    let threshold = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let program: crate::Program = Program {
        version: crate::IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, threshold],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
                inputs: vec![player, threshold],
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).unwrap();
    assert_eq!(QueryKind::ControlledCreaturesPowerAtLeastCount.tag(), 62);
    assert_eq!(
        QueryKind::from_tag(62),
        Some(QueryKind::ControlledCreaturesPowerAtLeastCount)
    );
    let mut missing = program.clone();
    missing.required_capabilities.clear();
    assert_eq!(
        verify(&missing, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
    for (input, output) in [
        (ValueType::Object, ValueType::Int),
        (ValueType::Player, ValueType::Bool),
    ] {
        let wrong_player = Register::new(0, input);
        let wrong_count = Register::new(2, output);
        let wrong = Program {
            parameters: vec![wrong_player, threshold],
            operations: vec![
                Operation::Query {
                    out: wrong_count,
                    kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
                    inputs: vec![wrong_player, threshold],
                },
                Operation::Return,
            ],
            ..program.clone()
        };
        assert!(verify(&wrong, &NativeRegistry::default()).is_err());
    }
}
