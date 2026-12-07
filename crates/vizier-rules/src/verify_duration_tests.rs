use super::{
    BTreeSet, CONTINUATION_VERSION, DurationKind, IR_VERSION, NativeRegistry, Operation, Program,
    ProgramKind, Register, ValueType, VerificationErrorKind, verify,
};
use crate::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationObject, DurationPlayer,
    DurationStep,
};

#[test]
fn counter_duration_accepts_typed_counter_and_rejects_duplicates() {
    for counter in [
        crate::CounterKind::Mire,
        crate::CounterKind::Charge,
        crate::CounterKind::Ice,
    ] {
        let condition = DurationCondition::ObjectHasCounter {
            object: DurationObject::Affected,
            counter,
        };
        let mut program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ConstDuration {
                    out: Register::new(0, ValueType::Duration),
                    value: DurationKind::WhileConditions(vec![condition]),
                },
                Operation::Return,
            ],
        };
        verify(&program, &NativeRegistry::default()).unwrap();
        let Operation::ConstDuration { value, .. } = &mut program.operations[0] else {
            panic!("duration");
        };
        *value = DurationKind::WhileConditions(vec![condition, condition]);
        assert_eq!(
            verify(&program, &NativeRegistry::default())
                .unwrap_err()
                .kind,
            VerificationErrorKind::InvalidSemanticValue
        );
    }
}

#[test]
fn permanent_duration_is_verified_only_by_ir_v3() {
    let duration = Register::new(0, ValueType::Duration);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::Return,
        ],
    };
    assert!(verify(&program, &NativeRegistry::default()).is_ok());

    program.version = 2;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("IR v2 cannot carry permanent duration")
            .kind,
        VerificationErrorKind::UnsupportedIrVersion
    );
}

#[test]
fn while_source_remains_tapped_duration_verifies() {
    let duration = Register::new(0, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::WhileSourceRemainsTapped,
            },
            Operation::Return,
        ],
    };

    assert!(verify(&program, &NativeRegistry::default()).is_ok());
}

#[test]
fn conditional_and_next_upkeep_durations_verify() {
    for value in [
        DurationKind::WhileConditions(vec![
            DurationCondition::ObjectIsTapped {
                object: DurationObject::Source,
            },
            DurationCondition::CompareCharacteristics {
                left_object: DurationObject::Affected,
                left: DurationCharacteristic::Power,
                comparison: DurationComparison::LessThanOrEqual,
                right_object: DurationObject::Source,
                right: DurationCharacteristic::Power,
            },
        ]),
        DurationKind::UntilNextStep {
            player: DurationPlayer::EffectController,
            step: DurationStep::Upkeep,
        },
    ] {
        let duration = Register::new(0, ValueType::Duration);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ConstDuration {
                    out: duration,
                    value,
                },
                Operation::Return,
            ],
        };
        assert!(verify(&program, &NativeRegistry::default()).is_ok());
    }
}

#[test]
fn empty_conditional_duration_fails_closed() {
    let duration = Register::new(0, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::WhileConditions(Vec::new()),
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("empty duration condition set")
            .kind,
        VerificationErrorKind::InvalidSemanticValue
    );
}

#[test]
fn conditional_duration_requires_canonical_unique_conditions() {
    let tapped = DurationCondition::ObjectIsTapped {
        object: DurationObject::Source,
    };
    let comparison = DurationCondition::CompareCharacteristics {
        left_object: DurationObject::Affected,
        left: DurationCharacteristic::Power,
        comparison: DurationComparison::LessThanOrEqual,
        right_object: DurationObject::Source,
        right: DurationCharacteristic::Power,
    };

    for conditions in [vec![tapped, tapped], vec![comparison, tapped]] {
        let duration = Register::new(0, ValueType::Duration);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::WhileConditions(conditions),
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            verify(&program, &NativeRegistry::default())
                .expect_err("non-canonical duration condition set")
                .kind,
            VerificationErrorKind::InvalidSemanticValue
        );
    }
}
