use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn entries_survive_departure_and_reset_each_turn() {
    entry_control_is_not_ownership();
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId([62; 16]), CARDS, &[BEARS, BEARS], &[]);
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(1)),
        Some(false)
    );
    let mut returned = Vec::new();
    for object in first {
        let role = engine.state.objects().get(object).unwrap().role.clone();
        let moved = move_object(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            1,
        );
        let object = move_object(&mut engine, moved, ZoneKind::Battlefield, None, role, 1);
        returned.push(object);
    }
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(1)),
        Some(true)
    );
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(2)),
        Some(false)
    );
    move_to_zone(
        &mut engine,
        returned[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    let record = engine.serialization_record();
    engine.batches.clear();
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(1)),
        Some(true)
    );
    let restored =
        crate::MagicEngine::from_serialization_record(engine.card_pack().clone(), record).unwrap();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = restored.semantic_reference_graph(viewer).unwrap();
        let root = crate::MagicEngine::from_semantic_graph(
            MatchId([63; 16]),
            [63; 32],
            restored.card_pack().clone(),
            &graph,
            &crate::game::test_support::recipient_truth(&restored, &graph),
        )
        .expect("independent recipient root retains entry control");
        assert_eq!(
            root.rules_query().player_celebration(PlayerId(1)),
            Some(true)
        );
        assert_eq!(
            root.rules_query().player_celebration(PlayerId(2)),
            Some(false)
        );
    }
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(1)),
        Some(false)
    );
}

fn move_object(
    engine: &mut crate::MagicEngine,
    object: vizier_core::ObjectId,
    zone: ZoneKind,
    player: Option<PlayerId>,
    role: ObjectRole,
    command: u64,
) -> vizier_core::ObjectId {
    let before: std::collections::BTreeSet<_> =
        engine.state.objects().iter().map(|(id, _)| id).collect();
    move_to_zone(engine, object, zone, player, role, command);
    engine
        .state
        .objects()
        .iter()
        .find_map(|(id, _)| (!before.contains(&id)).then_some(id))
        .unwrap()
}

fn entry_control_is_not_ownership() {
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId([64; 16]), CARDS, &[BEARS, BEARS], &[]);
    driver.finish_turn(&mut engine);
    for object in first {
        let mut role = engine.state.objects().get(object).unwrap().role.clone();
        let ObjectRole::Permanent(permanent) = &mut role else {
            panic!("permanent");
        };
        permanent.base_controller = PlayerId(2);
        let hand = move_object(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            1,
        );
        move_object(&mut engine, hand, ZoneKind::Battlefield, None, role, 1);
    }
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(1)),
        Some(false)
    );
    assert_eq!(
        engine.rules_query().player_celebration(PlayerId(2)),
        Some(true)
    );
}
