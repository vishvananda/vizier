use std::collections::BTreeSet;

use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn forced_land_mana_transfer_action_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ForceLandManaAbilitiesAndTransferPool),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ForceLandManaAbilitiesAndTransferPool,
                inputs: vec![target],
                continuation_slot: Some(0),
                item_bound: 8,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded forced mana transfer");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("forced mana transfer decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded forced mana transfer"),
        program
    );
    decoder.finish().expect("complete program");
}
