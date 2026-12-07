use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ProposalKind, SelectorKind,
    ValueType,
};

#[test]
fn top_objects_in_ordered_region_round_trips() {
    crate::rules_text::trigger_scry_decoding_requires_the_controllers_library_as_destination();
    let region = Register::new(0, ValueType::Region);
    let count = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![region],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 3,
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![region, count],
                maximum: 3,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded ordered-region selector program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("ordered-region selector program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded ordered-region selector program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn simultaneous_zone_move_block_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let destination = Register::new(1, ValueType::Region);
    let controller = Register::new(2, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, destination, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::ZoneMoveProposal]),
        operations: vec![
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, destination, controller],
                }],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded simultaneous zone-move program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("simultaneous zone-move program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded simultaneous zone-move program"),
        program
    );
    decoder.finish().expect("complete program");
}
