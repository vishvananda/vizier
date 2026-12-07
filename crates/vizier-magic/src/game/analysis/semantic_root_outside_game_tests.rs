use super::*;

#[test]
fn recipient_roots_reconstruct_private_outside_game_inventory() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bears = pack.id_for_oracle(BEARS).expect("Bears");
    let players = [PlayerId(1), PlayerId(2)];
    let topology = crate::state::TopologyDescriptor::standard_two_player(players, 20_i64.into());
    let engine = MagicEngine::new_with_topology_and_outside_game(
        MatchId([171; 16]),
        [172; 32],
        pack.clone(),
        &topology,
        vec![
            (players[0], vec![forest; 10]),
            (players[1], vec![mountain; 10]),
        ],
        vec![(players[0], vec![bears; 2]), (players[1], vec![forest])],
        3,
    )
    .expect("sideboard-bearing match");
    let graph = engine.semantic_reference_graph(players[0]).expect("graph");
    assert_eq!(graph.players[0].outside_game, 2);
    assert_eq!(graph.players[1].outside_game, 1);
    assert_eq!(graph.recipient_outside_game, vec![bears; 2]);
    assert_eq!(
        engine
            .semantic_reference_graph(players[1])
            .expect("other graph")
            .recipient_outside_game,
        vec![forest]
    );
    let hidden_twin = MagicEngine::new_with_topology_and_outside_game(
        MatchId([171; 16]),
        [172; 32],
        pack.clone(),
        &topology,
        vec![
            (players[0], vec![forest; 10]),
            (players[1], vec![mountain; 10]),
        ],
        vec![(players[0], vec![mountain; 2]), (players[1], vec![forest])],
        3,
    )
    .expect("other private inventory");
    assert_eq!(
        engine
            .semantic_reference_graph(players[1])
            .expect("other graph"),
        hidden_twin
            .semantic_reference_graph(players[1])
            .expect("private twin graph")
    );

    let mut hypothesis = truth(&engine, &graph);
    hypothesis.outside_game.remove(&players[1]);
    let missing = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([173; 16]),
        [174; 32],
        pack.clone(),
        &graph,
        &hypothesis,
    );
    assert!(matches!(
        missing,
        Err(crate::SimulationError::IncompleteKnowledge)
    ));

    hypothesis.outside_game.insert(players[1], vec![forest]);
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([173; 16]),
        [174; 32],
        pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("recipient root with sideboards");
    assert_eq!(
        root.semantic_reference_graph(players[0])
            .expect("root graph"),
        graph
    );

    let mut forged = hypothesis.clone();
    forged.outside_game.insert(players[0], vec![mountain; 2]);
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([177; 16]),
            [178; 32],
            pack.clone(),
            &graph,
            &forged,
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));

    // The other player's hypothesized card is not in this recipient's graph.
    hypothesis.outside_game.insert(players[1], vec![mountain]);
    let (alternative, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([175; 16]),
        [176; 32],
        pack,
        &graph,
        &hypothesis,
    )
    .expect("alternative private inventory");
    assert_eq!(
        alternative
            .semantic_reference_graph(players[0])
            .expect("other graph"),
        graph
    );
}

#[test]
fn cost_root_retains_private_outside_game_count_without_assigning_faces() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bears = pack.id_for_oracle(BEARS).expect("Bears");
    let players = [PlayerId(1), PlayerId(2)];
    let topology = crate::state::TopologyDescriptor::standard_two_player(players, 20_i64.into());
    for private_sideboard in [forest, mountain] {
        let engine = MagicEngine::new_with_topology_and_outside_game(
            MatchId([181; 16]),
            [182; 32],
            pack.clone(),
            &topology,
            vec![
                (players[0], vec![forest; 10]),
                (players[1], vec![mountain; 10]),
            ],
            vec![
                (players[0], vec![bears; 2]),
                (players[1], vec![private_sideboard]),
            ],
            3,
        )
        .expect("private sideboard match");
        let view = projected_view(&engine, players[0]);
        let facts = crate::RecipientPaymentFacts::from_view(
            &pack,
            view.recipient().graph(),
            view.recipient().knowledge(),
            view.recipient().rights(),
        )
        .expect("recipient facts");
        let (root, _) = MagicEngine::from_payment_facts_with_bindings(
            MatchId([183; 16]),
            [184; 32],
            pack.clone(),
            view.recipient().graph(),
            &facts,
        )
        .expect("sparse cost root");
        assert!(root.player(players[1]).unwrap().outside_game.is_empty());
        assert_eq!(
            root.semantic_reference_graph(players[0]).unwrap(),
            *view.recipient().graph()
        );
    }
}
