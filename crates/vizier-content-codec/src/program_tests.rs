use super::*;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionContractIr, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, CapabilityIr,
    IR_VERSION, ObjectPredicate, ProgramKind, ValueType,
};

/// A one-word vocabulary standing in for a game's query, action and
/// contribution leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Word {
    Low,
    High,
}

impl Leaf for Word {
    fn encode(self, encoder: &mut Encoder) {
        encode_action_tag(encoder, ProgramAction::tag(self));
    }
    fn decode(decoder: &mut Decoder<'_>) -> Result<Self, CodecError> {
        match decode_action_tag(decoder)? {
            7 => Ok(Self::Low),
            300 => Ok(Self::High),
            _ => Err(CodecError::InvalidReference),
        }
    }
}

impl ProgramAction for Word {
    const IR_VERSION: u16 = IR_VERSION;
    fn contract(self) -> ActionContractIr<Self> {
        ActionContractIr {
            inputs: &[],
            required_capabilities: &[],
            allowed_program_kinds: &[ProgramKind::Resolution],
            visibility: ActionVisibility::Public,
            suspension: ActionSuspension::Never,
            base_work: 1,
            per_item_work: 0,
        }
    }
    fn tag(self) -> u16 {
        match self {
            Self::Low => 7,
            Self::High => 300,
        }
    }
}

type WordProgram = Program<Word, Word, Word>;

fn decode_words(bytes: &[u8]) -> Result<WordProgram, CodecError> {
    let mut decoder: Decoder = Decoder::new(bytes)?;
    let program = decode_program(&mut decoder)?;
    decoder.finish()?;
    Ok(program)
}

#[test]
fn a_program_round_trips_with_its_leaves_and_capabilities() {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let program: WordProgram = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            CapabilityIr::CoreAction(Word::High),
            CapabilityIr::DrawProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: Word::Low,
                inputs: vec![player],
            },
            Operation::If {
                condition: count,
                then_operations: vec![Operation::ApplyAction {
                    kind: Word::High,
                    inputs: vec![player, count],
                    continuation_slot: Some(3),
                    item_bound: 2,
                }],
                else_operations: vec![Operation::EmitContribution {
                    kind: Word::Low,
                    inputs: Vec::new(),
                }],
            },
            Operation::Return,
        ],
    };
    let mut encoder: Encoder = Encoder::default();
    encode_program(&mut encoder, &program).unwrap();
    assert_eq!(decode_words(&encoder.finish()).unwrap(), program);
}

/// Two operations with one number read back as the first of them.
#[test]
fn a_number_function_a_repeated_payment_and_an_entering_selection_have_their_own_numbers() {
    let register = |index, value_type| Register::new(index, value_type);
    let (count, objects, player) = (
        register(1, ValueType::Int),
        register(2, ValueType::ObjectSet),
        register(3, ValueType::Player),
    );
    let program: WordProgram = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![count, objects, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::IntegerFunction {
                out: register(4, ValueType::Int),
                function: vizier_rules::IntegerFunction::Power,
                inputs: vec![count, count],
            },
            Operation::PayCost {
                out: register(5, ValueType::Bool),
                cost: vizier_rules::ManaCostOperand {
                    symbols: vec![vizier_rules::ManaCostSymbol::Generic(1)],
                    generic: None,
                    mandatory: false,
                    of: None,
                    less: 0,
                    any: false,
                    repeated: true,
                },
                payer: player,
            },
            Operation::SelectEntering {
                out: register(6, ValueType::ObjectSet),
                objects,
                predicate: ObjectPredicate::HasBasicLandType,
                inputs: vec![count],
                maximum: 8,
                owners_control: true,
            },
            Operation::Return,
        ],
    };
    let mut encoder: Encoder = Encoder::default();
    encode_program(&mut encoder, &program).unwrap();
    assert_eq!(decode_words(&encoder.finish()).unwrap(), program);
}

#[test]
fn action_tags_use_one_byte_below_255_and_refuse_noncanonical_escapes() {
    for (tag, bytes) in [(7, vec![7]), (254, vec![254]), (255, vec![255, 255, 0])] {
        let mut encoder: Encoder = Encoder::default();
        encode_action_tag(&mut encoder, tag);
        assert_eq!(encoder.finish(), bytes);
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_action_tag(&mut decoder).unwrap(), tag);
        decoder.finish().unwrap();
    }
    for bytes in [&[255][..], &[255, 1], &[255, 254, 0]] {
        assert!(decode_action_tag(&mut Decoder::<CodecError>::new(bytes).unwrap()).is_err());
    }
}

fn header() -> Encoder {
    let mut e = Encoder::default();
    e.u16(IR_VERSION);
    e.u16(CONTINUATION_VERSION);
    e.u8(program_kind_tag(ProgramKind::Resolution));
    e.u32(0);
    e.u32(0);
    e
}

#[test]
fn shared_decoder_refuses_duplicate_capabilities_counts_opcodes_and_depth() {
    let mut e = header();
    e.u32(2);
    e.u8(1);
    e.u8(1);
    e.u32(0);
    assert_eq!(decode_words(&e.finish()), Err(CodecError::InvalidReference));
    let mut e = header();
    e.u32(0);
    e.u32(u32::MAX);
    assert_eq!(decode_words(&e.finish()), Err(CodecError::LimitExceeded));
    let mut e = header();
    e.u32(0);
    e.u32(1);
    e.u8(255);
    assert_eq!(
        decode_words(&e.finish()),
        Err(CodecError::UnknownTag {
            kind: "operation",
            tag: 255
        })
    );
    let mut e = header();
    e.u32(0);
    for _ in 0..66 {
        e.u32(1);
        e.u8(30);
        e.u16(1);
    }
    e.u32(1);
    e.u8(16);
    assert_eq!(decode_words(&e.finish()), Err(CodecError::LimitExceeded));
}

/// Every predicate node round-trips; a predicate past the node or depth
/// bound is refused while decoding.
#[test]
fn object_predicates_round_trip_and_decode_within_their_bounds() {
    use vizier_rules::{MAXIMUM_PREDICATE_DEPTH, MAXIMUM_PREDICATE_NODES, ObjectPredicate};
    let player = Register::new(0, ValueType::Player);
    let subtype = Register::new(1, ValueType::Subtype);
    let objects = Register::new(2, ValueType::ObjectSet);
    let out = Register::new(3, ValueType::ObjectSet);
    let program_with = |predicate: ObjectPredicate| -> WordProgram {
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player, subtype, objects],
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::SelectMatching {
                    out,
                    objects,
                    predicate,
                    inputs: vec![player, subtype],
                    maximum: 1024,
                },
                Operation::Return,
            ],
        }
    };
    let every = ObjectPredicate::All(vec![
        ObjectPredicate::Any(vec![
            ObjectPredicate::CardTypes(3),
            ObjectPredicate::Supertype(1),
            ObjectPredicate::Subtype(1),
            ObjectPredicate::Colors(5),
            ObjectPredicate::Keyword(-2),
        ]),
        ObjectPredicate::Not(Box::new(ObjectPredicate::ControlledBy(0))),
        ObjectPredicate::ControlledByOpponentOf(0),
        ObjectPredicate::OwnedBy(0),
        ObjectPredicate::Token,
        ObjectPredicate::SameObject(2),
        ObjectPredicate::Tapped,
        ObjectPredicate::Attacking,
        ObjectPredicate::Blocking,
        ObjectPredicate::State(vizier_rules::ObjectStateFact::Commander),
        ObjectPredicate::State(vizier_rules::ObjectStateFact::Renowned),
        ObjectPredicate::CardName(Box::new(vizier_core::Hash256([43; 32]))),
        ObjectPredicate::CounterCount {
            kind: Some(vizier_rules::CounterKind::PlusOnePlusOne),
            comparison: vizier_rules::IntegerComparison::GreaterThan,
            value: 0,
        },
        ObjectPredicate::CounterCount {
            kind: None,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            value: 3,
        },
        ObjectPredicate::Compare {
            number: vizier_rules::ObjectNumber::Power,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            value: -2,
        },
        ObjectPredicate::CompareInput {
            number: vizier_rules::ObjectNumber::ManaValue,
            comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
            input: 1,
        },
    ]);
    let program = program_with(every);
    let mut encoder: Encoder = Encoder::default();
    encode_program(&mut encoder, &program).unwrap();
    assert_eq!(decode_words(&encoder.finish()).unwrap(), program);
    for oversized in [
        (0..=MAXIMUM_PREDICATE_DEPTH).fold(ObjectPredicate::Token, |inner, _| {
            ObjectPredicate::Not(Box::new(inner))
        }),
        ObjectPredicate::All(vec![ObjectPredicate::Tapped; MAXIMUM_PREDICATE_NODES]),
    ] {
        let mut encoder: Encoder = Encoder::default();
        encode_program(&mut encoder, &program_with(oversized)).unwrap();
        assert_eq!(
            decode_words(&encoder.finish()),
            Err(CodecError::LimitExceeded)
        );
    }
}

#[test]
fn object_number_comparisons_reject_unknown_operands() {
    for (bytes, kind) in [
        (&[19, 255][..], "counter_kind"),
        (&[19, 1, 255][..], "integer_comparison"),
        (&[17, 255][..], "object_number"),
        (&[17, 1, 255][..], "integer_comparison"),
        (&[24, 255][..], "object_number"),
        (&[24, 1, 255][..], "integer_comparison"),
        (&[255][..], "object_predicate"),
    ] {
        let mut decoder = Decoder::<CodecError>::new(bytes).unwrap();
        assert_eq!(
            crate::decode_predicate(&mut decoder),
            Err(CodecError::unknown_tag(kind, 255))
        );
    }
}

#[test]
fn aggregate_operands_round_trip_and_reject_unknown_tags() {
    use vizier_rules::{ObjectNumber, ObjectReduction};

    for reduction in [
        ObjectReduction::Sum,
        ObjectReduction::Maximum,
        ObjectReduction::Minimum,
        ObjectReduction::CountDistinct,
    ] {
        let operation: Operation<Word, Word, Word> = Operation::AggregateObjects {
            out: Register::new(1, ValueType::Int),
            objects: Register::new(0, ValueType::ObjectSet),
            measure: vizier_rules::ObjectMeasure::Number(ObjectNumber::ManaValue),
            reduction,
            maximum: 800,
        };
        let mut encoder: Encoder = Encoder::default();
        encode_operation(&mut encoder, &operation, 0).unwrap();
        let bytes = encoder.finish();
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_operation(&mut decoder, 0).unwrap(), operation);
        decoder.finish().unwrap();
        for (offset, kind) in [(4, "object_number"), (3, "object_reduction")] {
            let mut invalid = bytes.clone();
            invalid[bytes.len() - offset] = 255;
            let mut decoder: Decoder = Decoder::new(&invalid).unwrap();
            assert_eq!(
                decode_operation::<Word, Word, Word, _>(&mut decoder, 0),
                Err(CodecError::UnknownTag { kind, tag: 255 })
            );
        }
    }
}

#[test]
fn cast_position_wire_requires_a_known_number_and_positive_ordinal() {
    use vizier_rules::{IntegerComparison, ObjectNumber, verify_predicate_inputs};

    for value in [-1, 0, 1, 2, i64::MAX] {
        let predicate = ObjectPredicate::Compare {
            number: ObjectNumber::CastPositionThisTurn,
            comparison: IntegerComparison::Equal,
            value,
        };
        let mut encoder: Encoder = Encoder::default();
        crate::encode_predicate(&mut encoder, &predicate).unwrap();
        let mut bytes = encoder.finish();
        assert_eq!(&bytes[..2], &[17, 114]);
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        let round_trip = crate::decode_predicate(&mut decoder).unwrap();
        decoder.finish().unwrap();
        assert_eq!(round_trip, predicate);
        assert_eq!(verify_predicate_inputs(&round_trip, &[]).is_ok(), value > 0);
        bytes[1] = 255;
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            crate::decode_predicate(&mut decoder),
            Err(CodecError::unknown_tag("object_number", 255))
        );
    }
}

#[test]
fn controller_graveyard_count_wire_and_admission_agree() {
    use vizier_rules::{IntegerComparison, ObjectNumber, ValueType, verify_predicate_inputs};

    let number = ObjectNumber::ControllerGraveyardCardCount;
    let round_trip = |predicate: &ObjectPredicate| {
        let mut encoder: Encoder = Encoder::default();
        crate::encode_predicate(&mut encoder, predicate).unwrap();
        let bytes = encoder.finish();
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        let result = crate::decode_predicate(&mut decoder).unwrap();
        decoder.finish().unwrap();
        (bytes, result)
    };
    for comparison in IntegerComparison::ALL {
        for value in [-1, 0, 3, i64::MAX] {
            let predicate = ObjectPredicate::Compare {
                number,
                comparison,
                value,
            };
            let (bytes, decoded) = round_trip(&predicate);
            assert_eq!(&bytes[..2], &[17, 112]);
            assert_eq!(decoded, predicate);
            assert!(verify_predicate_inputs(&decoded, &[]).is_ok());
        }
    }

    // The shared codec is structural: callers must apply semantic admission
    // after decoding, including for predicates nested inside connectives.
    for (predicate, inputs) in [
        (
            ObjectPredicate::CompareInput {
                number,
                comparison: IntegerComparison::Equal,
                input: 0,
            },
            vec![ValueType::Int],
        ),
        (
            ObjectPredicate::ParityInput { number, input: 0 },
            vec![ValueType::Int],
        ),
        (
            ObjectPredicate::ExtremeAmongPresent {
                number,
                highest: true,
                member: Box::new(ObjectPredicate::Token),
            },
            vec![],
        ),
    ] {
        let nested = ObjectPredicate::Not(Box::new(predicate));
        let (_, decoded) = round_trip(&nested);
        assert_eq!(decoded, nested);
        assert!(verify_predicate_inputs(&decoded, &inputs).is_err());
    }

    let (bytes, _) = round_trip(&ObjectPredicate::Compare {
        number,
        comparison: IntegerComparison::Equal,
        value: 3,
    });
    for tag in u8::MIN..=u8::MAX {
        if ObjectNumber::from_tag(tag).is_none() {
            let mut invalid = bytes.clone();
            invalid[1] = tag;
            let mut decoder: Decoder = Decoder::new(&invalid).unwrap();
            assert_eq!(
                crate::decode_predicate(&mut decoder),
                Err(CodecError::unknown_tag("object_number", tag))
            );
        }
    }
}

#[test]
fn controller_count_program_codec_preserves_ir_version_for_admission() {
    use vizier_rules::{IntegerComparison, ObjectNumber};

    for version in [IR_VERSION - 1, IR_VERSION, IR_VERSION + 1] {
        let objects = Register::new(0, ValueType::ObjectSet);
        let program: WordProgram = Program {
            version,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![objects],
            captures: Vec::new(),
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::SelectMatching {
                    out: Register::new(1, ValueType::ObjectSet),
                    objects,
                    predicate: ObjectPredicate::Compare {
                        number: ObjectNumber::ControllerGraveyardCardCount,
                        comparison: IntegerComparison::Equal,
                        value: 3,
                    },
                    inputs: vec![],
                    maximum: 8,
                },
                Operation::Return,
            ],
        };
        let mut encoder: Encoder = Encoder::default();
        encode_program(&mut encoder, &program).unwrap();
        let bytes = encoder.finish();
        assert_eq!(&bytes[..2], &version.to_le_bytes());
        assert_eq!(decode_words(&bytes).unwrap(), program);
    }
}

#[test]
fn keyword_families_keep_their_tags_and_refuse_unknown_values() {
    use vizier_rules::KeywordFamilyFact as Family;

    let families = [
        Family::Flashback,
        Family::Disturb,
        Family::Freerunning,
        Family::Kicker,
        Family::Mutate,
        Family::Cycling,
        Family::Morph,
        Family::Disguise,
        Family::Toxic,
        Family::Decayed,
        Family::Unearth,
        Family::Modular,
        Family::Fading,
        Family::Exhaust,
        Family::Embalm,
        Family::Eternalize,
        Family::Warp,
        Family::Blitz,
        Family::Foretell,
        Family::DoctorsCompanion,
        Family::Convoke,
        Family::Cascade,
        Family::LevelUp,
    ];
    for (index, family) in families.into_iter().enumerate() {
        let tag = u8::try_from(index + 1).unwrap();
        assert_eq!(family.tag(), tag);
        assert_eq!(Family::from_tag(tag), Some(family));
        let predicate = ObjectPredicate::KeywordFamily(family);
        let mut encoder: Encoder = Encoder::default();
        crate::encode_predicate(&mut encoder, &predicate).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [30, tag]);
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(crate::decode_predicate(&mut decoder).unwrap(), predicate);
        decoder.finish().unwrap();
    }
    assert_eq!(Family::from_tag(0), None);
    assert_eq!(Family::from_tag(255), None);
    for tag in u8::MIN..=u8::MAX {
        if Family::from_tag(tag).is_none() {
            let bytes = [30, tag];
            let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(
                crate::decode_predicate(&mut decoder),
                Err(CodecError::unknown_tag("keyword_family", tag))
            );
        }
    }
}
