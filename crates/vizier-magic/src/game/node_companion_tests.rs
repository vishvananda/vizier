//! Node-lowered Companion conditions govern the pregame choice.
use super::companion::CompanionSelection;
use super::test_support::{Driver, node_fixture_pack, recipient_truth};
use crate::{MagicEngine, PinnedMatchDecks, PinnedMatchScenario, SetupError};
use vizier_core::{Hash256, MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn pack() -> crate::CardPack {
    node_fixture_pack(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cbd1","name":"Even Companion Witness","layout":"normal","mana_cost":"{2}","type_line":"Legendary Creature — Cat","power":"3","toughness":"3","oracle_text":"Companion — Your starting deck contains only cards with even mana values.","keywords":["Companion"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cbd2","name":"Even Deck Witness","layout":"normal","mana_cost":"{2}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cbd3","name":"Odd Deck Witness","layout":"normal","mana_cost":"{3}","type_line":"Creature — Bear","power":"3","toughness":"3","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000cbd4","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#
    ))
}

#[test]
fn node_companion_accepts_valid_deck_refuses_odd_card_and_reconstructs_both_roots() {
    let pack = pack();
    let id = |name| pack.id_for_name(name).unwrap();
    let condition = pack.abilities(id("Even Companion Witness"))[0];
    assert_eq!(
        vizier_content_magic::decode_companion(
            pack.catalog()
                .program(condition.primary_program().unwrap())
                .unwrap()
        ),
        Some(vizier_content_magic::CompanionCondition::EvenManaValues)
    );
    let land = id("Forest");
    let candidate = id("Even Companion Witness");
    let decks = |card| PinnedMatchDecks {
        main: [(A, vec![land, card]), (B, vec![land, land])],
        sideboards: [(A, vec![candidate]), (B, vec![])],
    };
    let scenario = PinnedMatchScenario {
        opening_ante: None,
        opening_hand: 1,
        starting_life: [20; 2],
        ante: false,
        opening_permanents: vec![],
    };
    let selection = CompanionSelection {
        choices: vec![(A, 0)],
        minimum_deck_size: 0,
    };
    assert!(matches!(
        MagicEngine::new_shuffled_pinned_companion_scenario(
            MatchId([114; 16]),
            [114; 32],
            pack.clone(),
            decks(id("Odd Deck Witness")),
            &scenario,
            &selection,
            Hash256([0; 32])
        ),
        Err(SetupError::InvalidCompanion)
    ));
    let engine = MagicEngine::new_shuffled_pinned_companion_scenario(
        MatchId([115; 16]),
        [115; 32],
        pack.clone(),
        decks(id("Even Deck Witness")),
        &scenario,
        &selection,
        Hash256([0; 32]),
    )
    .unwrap();
    Driver::new().checkpoint(&engine);
    for viewer in [A, B] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut hypothesis = recipient_truth(&engine, &graph);
        for player in [A, B] {
            hypothesis.outside_game.insert(
                player,
                engine
                    .player(player)
                    .unwrap()
                    .outside_game
                    .iter()
                    .map(|component| engine.component_definition(*component).unwrap())
                    .collect(),
            );
        }
        let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([116; 16]),
            [116; 32],
            pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}
