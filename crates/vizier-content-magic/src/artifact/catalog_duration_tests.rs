use super::*;

#[test]
fn counter_duration_compatibility_artifact_round_trips() {
    for &counter in crate::CounterKind::ALL {
        for object in [DurationObject::Source, DurationObject::Affected] {
            let value = DurationKind::WhileConditions(vec![DurationCondition::ObjectHasCounter {
                object,
                counter,
            }]);
            let mut encoder = Encoder::default();
            encode_duration_kind(&mut encoder, &value).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode_duration_kind(&mut decoder).unwrap(), value);
            decoder.finish().unwrap();
        }
    }
}

#[test]
fn permanent_duration_program_round_trips() {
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
                value: DurationKind::Permanent,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn conditional_and_next_upkeep_duration_programs_round_trip() {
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
        DurationKind::UntilNextTurn {
            player: DurationPlayer::EffectController,
        },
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
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encoded program");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("program decoder");
        assert_eq!(
            decode_program(&mut decoder).expect("decoded program"),
            program
        );
        decoder.finish().expect("complete program");
    }
}
