use super::*;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionContractIr, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, CapabilityIr,
    IR_VERSION, ProgramKind, ValueType,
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
