use super::{RoomUnlock, TargetRef, mutations};
use crate::game::command::BoundaryPlan;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::game::{MagicCommandMeta, MagicOutcome};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, RoomDoor, RuleTag, RulesSource};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

#[test]
fn unlocked_door_trigger_keeps_controller_after_same_batch_control_change() {
    let room = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ));
    let (mut engine, _, _, objects, _) = setup_battlefield(
        MatchId([74; 16]),
        &format!("{CARDS}\n{room}\n"),
        &["f7574379-d10e-4bbf-b0b1-13feee753d8b"],
        &[],
    );
    let room = objects[0];
    let before = engine.state().clone();
    let batch_start = engine.batches().len();
    let mut changes = mutations(
        engine.rules_query(),
        &TargetRef::Object(room),
        RoomUnlock::Door(RoomDoor::Left),
        Some(true),
        PlayerId(1),
    );
    assert_eq!(changes.len(), 1);
    let ObjectRole::Permanent(original) = &engine.state().objects().get(room).unwrap().role else {
        panic!("Room starts as a permanent");
    };
    let original = original.clone();
    let mut transferred = original.clone();
    transferred.base_controller = PlayerId(2);
    changes.push(MagicEventKind::PermanentChanged {
        object: room,
        before: original,
        after: transferred,
        tapped_by: None,
    });
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state().revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state().revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(
            meta,
            RulesSource::Rule(RuleTag(709_005)),
            BoundaryPlan {
                before: changes,
                ..BoundaryPlan::default()
            },
        ),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        engine.current_characteristics(room).unwrap().controller,
        Some(PlayerId(2))
    );
    let triggers = engine
        .state()
        .active_objects()
        .filter_map(|(_, object)| match &object.role {
            ObjectRole::StackAbility(ability) if ability.source == ObjectReference::Live(room) => {
                Some(ability)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(triggers.len(), 1, "exactly one printed left-door trigger");
    assert_eq!(
        triggers[0].controller,
        PlayerId(1),
        "trigger controller is locked when the door opens"
    );
    let replayed = crate::MagicEngine::production_replay_with_pack(
        before,
        &engine.batches()[batch_start..],
        &engine.pack,
    )
    .unwrap();
    assert_eq!(replayed, *engine.state());
}
