use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn attached_object_move_verifies_explicit_source_destination_and_controller() {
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

    verify(&program, &NativeRegistry::default()).expect("typed attached-object move");
    let contract = ActionKind::MoveAttachedObject.contract();
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Target,
            ValueType::Region,
            ValueType::Player,
            ValueType::Bool,
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(
        contract.allowed_program_kinds,
        &[ProgramKind::Resolution, ProgramKind::TriggerResolution]
    );
}

#[test]
fn optional_attachment_verifies_explicit_player_source_and_candidates() {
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

    verify(&program, &NativeRegistry::default()).expect("typed optional attachment");
    let contract = ActionKind::MayAttachObject.contract();
    assert_eq!(
        contract.inputs,
        &[ValueType::Player, ValueType::Object, ValueType::ObjectSet]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(
        contract.allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
    assert_eq!(ActionKind::from_tag(54), Some(ActionKind::MayAttachObject));
}

#[test]
fn optional_face_down_creature_cast_verifies_explicit_player_and_bound() {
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

    verify(&program, &NativeRegistry::default()).expect("typed optional face-down creature cast");
    let contract = ActionKind::MayCastCreatureCardFaceDown.contract();
    assert_eq!(contract.inputs, &[ValueType::Player]);
    assert_eq!(contract.visibility, ActionVisibility::ControllerPrivate);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
    assert_eq!(
        ActionKind::from_tag(55),
        Some(ActionKind::MayCastCreatureCardFaceDown)
    );
}
