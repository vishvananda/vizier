use std::collections::BTreeSet;

use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn resource_equalization_action_round_trips() {
    let players = Register::new(0, ValueType::PlayerSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::EqualizeLandHandCreatureCounts),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 1_024,
            },
            Operation::ApplyAction {
                kind: ActionKind::EqualizeLandHandCreatureCounts,
                inputs: vec![players],
                continuation_slot: Some(0),
                item_bound: 1_024,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded resource equalization");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("resource equalization decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded resource equalization"),
        program
    );
    decoder.finish().expect("complete program");
}
