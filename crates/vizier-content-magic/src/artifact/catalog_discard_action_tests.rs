use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn singular_discard_hand_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::DiscardHand)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded singular discard-hand program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("singular discard-hand program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded singular discard-hand program"),
        program
    );
    decoder.finish().expect("complete program");
}
