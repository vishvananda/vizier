use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn departure_control_survives_history_removal_and_turn_reset() {
    for destination in [ZoneKind::Graveyard, ZoneKind::Exile, ZoneKind::Hand] {
        let (mut engine, _, mut driver, first, _) =
            setup_battlefield(MatchId([57; 16]), CARDS, &[BEARS], &[BEARS]);
        assert_eq!(
            engine
                .rules_query()
                .player_permanent_left_battlefield_this_turn(PlayerId(1)),
            Some(false)
        );
        move_to_zone(
            &mut engine,
            first[0],
            destination,
            (destination != ZoneKind::Exile).then_some(PlayerId(1)),
            ObjectRole::ZoneCard,
            1,
        );
        let record = engine.serialization_record();
        engine.batches.clear();
        assert_eq!(
            engine
                .rules_query()
                .player_permanent_left_battlefield_this_turn(PlayerId(1)),
            Some(true)
        );
        assert_eq!(
            engine
                .rules_query()
                .player_permanent_left_battlefield_this_turn(PlayerId(2)),
            Some(false)
        );
        let restored =
            crate::MagicEngine::from_serialization_record(engine.card_pack().clone(), record)
                .unwrap();
        assert_eq!(
            restored
                .rules_query()
                .player_permanent_left_battlefield_this_turn(PlayerId(1)),
            Some(true)
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = restored
                .semantic_reference_graph(viewer)
                .expect("recipient graph");
            let root = crate::MagicEngine::from_semantic_graph(
                MatchId([58; 16]),
                [58; 32],
                restored.card_pack().clone(),
                &graph,
                &crate::game::test_support::recipient_truth(&restored, &graph),
            )
            .expect("independent root retains departure control");
            assert_eq!(
                root.rules_query()
                    .player_permanent_left_battlefield_this_turn(PlayerId(1)),
                Some(true)
            );
            assert_eq!(
                root.rules_query()
                    .player_permanent_left_battlefield_this_turn(PlayerId(2)),
                Some(false)
            );
        }
        driver.finish_turn(&mut engine);
        assert_eq!(
            engine
                .rules_query()
                .player_permanent_left_battlefield_this_turn(PlayerId(1)),
            Some(false)
        );
    }
}
