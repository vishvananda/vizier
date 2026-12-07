use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::{ObjectLocation, ObjectReference, RegionId, TargetRef};

#[test]
fn attached_object_move_preserves_source_destination_and_controller() {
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
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::MoveAttachedObject));
    let ruleset = builder.freeze().expect("attached-object move ruleset");
    let source = TargetRef::Object(ObjectId::from_parts(17, 1));
    let destination = ObjectLocation {
        region: RegionId::from_index(3),
        container: None,
    };
    let controller = PlayerId(2);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(source.clone()),
                RuntimeValue::Region(destination),
                RuntimeValue::Player(controller),
                RuntimeValue::Bool(false),
            ],
        ),
        Ok(vec![ProgramEffect::MoveAttachedObject {
            source: source.clone(),
            destination,
            controller,
            tapped: false,
        }])
    );

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(source.clone()),
                RuntimeValue::Region(destination),
                RuntimeValue::Player(controller),
                RuntimeValue::Bool(true),
            ],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::ExileObjectFaceDown {
                target: source,
                destination,
                controller,
            },
        )])
    );
}

#[test]
fn optional_attachment_preserves_player_source_and_bounded_candidates() {
    crate::game::aura_return_packet_tests::attachment_count_includes_itself_without_an_artifact_type_in_the_catalog();
    crate::game::aura_return_packet_tests::enchanted_creature_replacement_returns_the_host_and_survives_checkpoint();
    crate::game::aura_return_packet_tests::returning_aura_uses_departed_controller_and_refuses_mandatory_cancellation();
    let player_register = Register::new(0, ValueType::Player);
    let source_register = Register::new(1, ValueType::Object);
    let candidates_register = Register::new(2, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player_register, source_register, candidates_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayAttachObject),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayAttachObject,
                inputs: vec![player_register, source_register, candidates_register],
                continuation_slot: Some(0),
                item_bound: 32,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("optional-attachment ruleset");
    let player = PlayerId(2);
    let source = ObjectReference::Live(ObjectId::from_parts(17, 1));
    let candidates = vec![
        ObjectReference::Live(ObjectId::from_parts(18, 1)),
        ObjectReference::Live(ObjectId::from_parts(19, 1)),
    ];

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Object(source.clone()),
                RuntimeValue::ObjectSet(candidates.clone()),
            ],
        ),
        Ok(vec![ProgramEffect::MayAttachObject {
            player,
            source,
            candidates,
        }])
    );
}

#[test]
fn optional_face_down_creature_cast_preserves_player_and_bound() {
    let player_register = Register::new(0, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayCastCreatureCardFaceDown),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayCastCreatureCardFaceDown,
                inputs: vec![player_register],
                continuation_slot: Some(0),
                item_bound: 1_024,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("face-down creature-cast ruleset");
    let player = PlayerId(2);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(player)],
        ),
        Ok(vec![ProgramEffect::MayCastCreatureCardFaceDown {
            player,
            maximum: 1_024,
        }])
    );
}
