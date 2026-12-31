use super::*;
use crate::game::boundary::{BoundaryEdge, BoundaryOccurrence};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MemoVerification,
    RuleTag, RulesSource, ScheduledPart, StepKind, TurnIdRef, TypedValue, ZoneKind,
};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn fixture() -> (MagicEngine, BoundaryTransition, Vec<ObjectId>) {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let definition = pack.id_for_name("Mountain").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: (0..3)
                .map(|_| PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let transition = BoundaryTransition {
        occurrences: smallvec::smallvec![BoundaryOccurrence {
            edge: BoundaryEdge::Start,
            part: ScheduledPart::Step(StepKind::Cleanup),
            turn: engine.active_flow().turn.turn,
            active_player: Some(PlayerId(1)),
        }],
    };
    let objects = engine.state.active_objects().map(|(id, _)| id).collect();
    (engine, transition, objects)
}

fn designation(engine: &MagicEngine, id: u64, permanent: bool) -> DesignationState {
    DesignationState {
        id: DesignationOccurrenceId(id),
        kind: DesignationKindId(991),
        slot: u16::try_from(id).unwrap(),
        value: TypedValue::Integer(1_i64.into()),
        source: RulesSource::Rule(RuleTag(991)),
        created_at: engine.state.next_timestamp,
        duration: if permanent {
            Duration::Permanent
        } else {
            Duration::UntilEndOfTurn(TurnIdRef {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                turn: engine.active_flow().turn.turn,
            })
        },
    }
}

#[test]
fn expiration_includes_new_planned_designations_and_uses_the_last_change() {
    let _verification = MemoVerification::enter();
    let (parent, transition, objects) = fixture();
    let game = parent.state.active_game_id();
    assert!(parent.state.objects_with_designations_in(game).is_empty());
    let mut engine = parent.clone();
    let existing = designation(&engine, 1, false);
    let added = designation(&engine, 2, false);
    let permanent = designation(&engine, 3, true);
    let player = designation(&engine, 4, false);
    engine
        .state
        .objects_mut()
        .get_mut(objects[0])
        .unwrap()
        .designations = vec![existing.clone()].into();
    let mut mutations = vec![
        MagicEventKind::ObjectDesignationsChanged {
            object: objects[1],
            before: vec![].into(),
            after: vec![permanent.clone()].into(),
        },
        MagicEventKind::ObjectDesignationsChanged {
            object: objects[1],
            before: vec![permanent.clone()].into(),
            after: vec![added.clone(), permanent.clone()].into(),
        },
        MagicEventKind::PlayerDesignationsChanged {
            game,
            player: PlayerId(1),
            before: vec![],
            after: vec![player.clone()],
        },
    ];
    let mut expected = mutations.clone();
    expected.extend([
        MagicEventKind::ObjectDesignationsChanged {
            object: objects[0],
            before: vec![existing].into(),
            after: vec![].into(),
        },
        MagicEventKind::ObjectDesignationsChanged {
            object: objects[1],
            before: vec![added, permanent.clone()].into(),
            after: vec![permanent].into(),
        },
        MagicEventKind::PlayerDesignationsChanged {
            game,
            player: PlayerId(1),
            before: vec![player],
            after: vec![],
        },
    ]);
    append(&engine, &transition, &mut mutations);
    assert_eq!(mutations, expected);
    assert!(parent.state.objects_with_designations_in(game).is_empty());
}

#[test]
fn a_planned_clear_and_permanent_designations_add_no_expiration() {
    let _verification = MemoVerification::enter();
    let (mut engine, transition, objects) = fixture();
    let expiring = designation(&engine, 1, false);
    let permanent = designation(&engine, 2, true);
    engine
        .state
        .objects_mut()
        .get_mut(objects[0])
        .unwrap()
        .designations = vec![expiring.clone()].into();
    engine
        .state
        .objects_mut()
        .get_mut(objects[1])
        .unwrap()
        .designations = vec![permanent].into();
    let mut mutations = vec![MagicEventKind::ObjectDesignationsChanged {
        object: objects[0],
        before: vec![expiring].into(),
        after: vec![].into(),
    }];
    let expected = mutations.clone();
    append(&engine, &transition, &mut mutations);
    assert_eq!(mutations, expected);
}
