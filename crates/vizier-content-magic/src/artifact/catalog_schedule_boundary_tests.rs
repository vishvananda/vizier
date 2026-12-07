//! Schedule-boundary constants survive the program codec; unknown tags are refused.
use super::*;

pub(super) fn schedule_boundary_program_round_trips() {
    let mut operations = (1..=8)
        .map(|tag| Operation::ConstScheduleBoundary {
            out: Register::new(u16::from(tag - 1), ValueType::ScheduleBoundary),
            value: ScheduleBoundaryKind::from_tag(tag).unwrap(),
        })
        .collect::<Vec<_>>();
    operations.push(Operation::Return);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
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

pub(super) fn schedule_boundary_codec_rejects_unknown_tags() {
    for tag in [0, 255] {
        assert!(decode_schedule_boundary_kind(tag).is_err());
    }
    for tag in 1..=8 {
        assert_eq!(
            schedule_boundary_kind_tag(decode_schedule_boundary_kind(tag).unwrap()),
            tag
        );
    }
}
