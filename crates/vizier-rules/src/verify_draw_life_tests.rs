use super::*;

pub(super) fn count_queries_require_player_filter_integer_and_state_capability() {
    for kind in [
        QueryKind::ControllerDevotion,
        QueryKind::ControlledPermanentCount,
    ] {
        let player = Register::new(0, ValueType::Player);
        let filter = Register::new(1, ValueType::Int);
        let count = Register::new(2, ValueType::Int);
        let program: crate::Program = Program {
            version: crate::IR_VERSION,
            continuation_version: crate::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player, filter],
            captures: Vec::new(),
            required_capabilities: [Capability::StateQuery].into(),
            operations: vec![
                Operation::Query {
                    out: count,
                    kind,
                    inputs: vec![player, filter],
                },
                Operation::Return,
            ],
        };
        verify(&program, &NativeRegistry::default()).expect("typed count query");
        let mut missing = program.clone();
        missing.required_capabilities.clear();
        assert_eq!(
            verify(&missing, &NativeRegistry::default())
                .unwrap_err()
                .kind,
            VerificationErrorKind::CapabilityMismatch
        );
        for (player_type, filter_type, output_type) in [
            (ValueType::Object, ValueType::Int, ValueType::Int),
            (ValueType::Player, ValueType::Bool, ValueType::Int),
            (ValueType::Player, ValueType::Int, ValueType::Bool),
        ] {
            let player = Register::new(0, player_type);
            let filter = Register::new(1, filter_type);
            let out = Register::new(2, output_type);
            let wrong = Program {
                parameters: vec![player, filter],
                operations: vec![
                    Operation::Query {
                        out,
                        kind,
                        inputs: vec![player, filter],
                    },
                    Operation::Return,
                ],
                ..program.clone()
            };
            assert!(verify(&wrong, &NativeRegistry::default()).is_err());
        }
        let mut missing_filter = program.clone();
        missing_filter.operations[0] = Operation::Query {
            out: count,
            kind,
            inputs: vec![player],
        };
        assert!(verify(&missing_filter, &NativeRegistry::default()).is_err());
    }
}
