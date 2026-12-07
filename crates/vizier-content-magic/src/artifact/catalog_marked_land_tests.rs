use std::collections::BTreeSet;

use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn marked_land_actions_round_trip() {
    let target = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let land_type = Register::new(2, ValueType::Int);
    assert_program_round_trip(&Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, counter, land_type],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::MarkLandWithCounteredBasicLandType,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MarkLandWithCounteredBasicLandType,
                inputs: vec![target, counter, land_type],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    });

    assert_program_round_trip(&Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![counter],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateMarkedLandCounterCleanup,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateMarkedLandCounterCleanup,
                inputs: vec![counter],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    });
}

fn assert_program_round_trip(program: &Program) {
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, program).expect("encoded marked-land action");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("marked-land action decoder");
    assert_eq!(
        &decode_program(&mut decoder).expect("decoded marked-land action"),
        program
    );
    decoder.finish().expect("complete program");
}
