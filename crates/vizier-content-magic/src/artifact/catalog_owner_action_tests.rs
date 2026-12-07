use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn object_owner_change_action_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, owner],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ChangeObjectOwner,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChangeObjectOwner,
                inputs: vec![target, owner],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded object-owner change program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("object-owner change program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded object-owner change program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn attached_object_move_action_round_trips() {
    let source = Register::new(0, ValueType::Target);
    let destination = Register::new(1, ValueType::Region);
    let controller = Register::new(2, ValueType::Player);
    let face_down = Register::new(3, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, destination, controller, face_down],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::MoveAttachedObject,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MoveAttachedObject,
                inputs: vec![source, destination, controller, face_down],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded attached-object move program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("attached-object move program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded attached-object move program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn optional_attachment_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let candidates = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, source, candidates],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayAttachObject),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayAttachObject,
                inputs: vec![player, source, candidates],
                continuation_slot: Some(0),
                item_bound: 32,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded optional-attachment program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("optional-attachment program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded optional-attachment program"),
        program
    );
    decoder.finish().expect("complete program");
}

#[test]
fn optional_face_down_creature_cast_action_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayCastCreatureCardFaceDown),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayCastCreatureCardFaceDown,
                inputs: vec![player],
                continuation_slot: Some(0),
                item_bound: 1_024,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded optional face-down creature cast");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("face-down creature cast decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded optional face-down creature cast"),
        program
    );
    decoder.finish().expect("complete program");
}
