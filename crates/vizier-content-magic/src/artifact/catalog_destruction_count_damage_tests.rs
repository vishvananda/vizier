use std::collections::BTreeSet;

use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn destruction_count_damage_action_round_trips() {
    let targets = Register::new(0, ValueType::TargetSet);
    let action = ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount;
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(action)]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![targets],
                continuation_slot: None,
                item_bound: 4,
            },
            Operation::Return,
        ],
    };

    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded destruction-count damage action");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("destruction-count damage action decoder");
    assert_eq!(
        decode_program(&mut decoder).expect("decoded destruction-count damage action"),
        program
    );
    decoder.finish().expect("complete program");
}
