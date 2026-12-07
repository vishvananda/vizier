use super::*;
use crate::IR_VERSION;

pub(super) fn distinct_power_query_has_a_stable_typed_capability_contract() {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let program: crate::Program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::ControlledCreatureDistinctPowerCount,
                inputs: vec![player],
            },
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).unwrap();
    assert_eq!(QueryKind::ControlledCreatureDistinctPowerCount.tag(), 66);
    assert_eq!(
        QueryKind::from_tag(66),
        Some(QueryKind::ControlledCreatureDistinctPowerCount)
    );
    assert_eq!(QueryKind::from_tag(255), None);
    let mut missing = program.clone();
    missing.required_capabilities.clear();
    assert_eq!(
        verify(&missing, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::CapabilityMismatch
    );
    let mut wrong = program;
    if let Operation::Query { inputs, .. } = &mut wrong.operations[0] {
        inputs.clear();
    }
    assert!(verify(&wrong, &NativeRegistry::default()).is_err());
}
