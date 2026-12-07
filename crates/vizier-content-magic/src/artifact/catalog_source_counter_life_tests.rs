use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn optional_source_counter_life_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let counter = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let life = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, counter, count, life],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayRemoveSourceCountersGainLife),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayRemoveSourceCountersGainLife,
                inputs: vec![player, counter, count, life],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded source-counter action program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("source-counter action program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded source-counter action program"),
        program
    );
    decoder.finish().expect("complete program");
}
