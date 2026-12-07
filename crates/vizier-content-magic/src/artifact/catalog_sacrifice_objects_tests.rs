use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn filtered_selection_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let candidates = Register::new(1, ValueType::ObjectSet);
    let count = Register::new(2, ValueType::Int);
    let nontokens = Register::new(3, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, candidates, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ObjectSelection),
        ]),
        operations: vec![
            Operation::Select {
                out: nontokens,
                selector: SelectorKind::ObjectsInSetWithoutTokens,
                inputs: vec![candidates],
                maximum: 32,
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs: vec![player, nontokens, count],
                continuation_slot: Some(0),
                item_bound: 32,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode filtered selection program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("filtered selection decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode filtered selection program"),
        program
    );
    decoder.finish().expect("complete program");
}
