use super::*;
use crate::{PuzzleCard, PuzzleSetup};

pub(super) fn recipient_root_binds_hand_handles_by_definition() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let definitions = [FOREST, MOUNTAIN, PLAINS, BEARS, GROWTH, BOLT, ELVES]
        .map(|oracle| pack.id_for_oracle(oracle).expect("definition"));
    let mut cards = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        for definition in definitions
            .into_iter()
            .chain([definitions[0], definitions[3]])
        {
            cards.push(zone_card(definition, player, ZoneKind::Hand));
        }
        for _ in 0..8 {
            cards.push(zone_card(definitions[0], player, ZoneKind::Library));
        }
    }
    let engine = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [84; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("engine");
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let hypothesis = truth(&engine, &graph);
        let mut permuted = graph.clone();
        permuted.recipient_hand.reverse();

        let root = MagicEngine::from_semantic_graph(
            MatchId([85; 16]),
            [85; 32],
            pack.clone(),
            &permuted,
            &hypothesis,
        )
        .expect("permuted recipient hand rows rebuild");

        let mut rebuilt = root.semantic_reference_graph(viewer).expect("root graph");
        let mut expected = graph.clone();
        rebuilt.recipient_hand.sort_by_key(|card| card.handle);
        expected.recipient_hand.sort_by_key(|card| card.handle);
        assert_eq!(rebuilt, expected);

        let mut invalid = graph.clone();
        invalid.recipient_hand[1].handle = invalid.recipient_hand[0].handle;
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([85; 16]),
                [85; 32],
                pack.clone(),
                &invalid,
                &hypothesis,
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
        let mut invalid = graph.clone();
        let different = invalid
            .recipient_hand
            .iter()
            .position(|card| card.definition != invalid.recipient_hand[0].definition)
            .expect("mixed hand");
        invalid.recipient_hand[different].definition = invalid.recipient_hand[0].definition;
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([85; 16]),
                [85; 32],
                pack.clone(),
                &invalid,
                &hypothesis,
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
        let mut invalid = graph;
        invalid.recipient_hand.pop();
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([85; 16]),
                [85; 32],
                pack.clone(),
                &invalid,
                &hypothesis,
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
    }
}

fn zone_card(definition: crate::DefinitionId, owner: PlayerId, zone: ZoneKind) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}
