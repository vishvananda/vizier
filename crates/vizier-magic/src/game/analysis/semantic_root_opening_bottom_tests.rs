//! Opening-hand bottoming must rebind individual hand cards on a fresh root.

use super::*;

fn pending_bottom() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let land = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let mut engine = MagicEngine::new_complete_match(
        MatchId([108; 16]),
        [108; 32],
        pack,
        [(PlayerId(1), vec![land; 9]), (PlayerId(2), vec![land; 9])],
        3,
    )
    .expect("match");
    for (player, command) in [
        (PlayerId(1), MagicCommand::Mulligan),
        (PlayerId(2), MagicCommand::KeepOpeningHand),
    ] {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(100 + u64::from(player.0)),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(engine.pending_object_group_decision().is_some());
    engine
}

fn pending_bottom_with_opening_permanents(seed: u8) -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let players = [PlayerId(1), PlayerId(2)];
    let mut engine = MagicEngine::new_shuffled_pinned_scenario(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        crate::PinnedMatchDecks {
            main: [
                (players[0], vec![forest; 9]),
                (players[1], vec![mountain; 9]),
            ],
            sideboards: [(players[0], vec![]), (players[1], vec![])],
        },
        &crate::PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 7,
            starting_life: [20; 2],
            ante: false,
            opening_permanents: [
                (players[0], forest),
                (players[0], forest),
                (players[1], mountain),
                (players[1], mountain),
            ]
            .into_iter()
            .map(|(player, definition)| crate::PinnedOpeningPermanent { player, definition })
            .collect(),
        },
        Hash256([seed; 32]),
    )
    .expect("opening scenario");
    for (player, command) in [
        (players[0], MagicCommand::Mulligan),
        (players[1], MagicCommand::KeepOpeningHand),
    ] {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(100 + u64::from(player.0)),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(engine.pending_object_group_decision().is_some());
    engine
}

#[test]
fn opening_permanents_keep_bottom_choice_stable_across_object_id_order() {
    let engine = (1..=28)
        .map(pending_bottom_with_opening_permanents)
        .find(|engine| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .windows(2)
                .any(|pair| pair[0] > pair[1])
        })
        .expect("scenario yields non-ID-ordered hand");
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_opening_bottom
        .as_ref()
        .expect("bottom choice");
    let mut hand_handles = graph
        .recipient_hand
        .iter()
        .map(|card| card.handle)
        .collect::<Vec<_>>();
    hand_handles.sort_unstable();
    assert_eq!(choice.candidates, hand_handles);
    let view = projected_view(&engine, viewer);
    let view_choice = view
        .recipient()
        .graph()
        .pending_opening_bottom
        .as_ref()
        .expect("player-view bottom choice");
    assert_eq!(
        view.view()
            .object_group
            .as_ref()
            .expect("decision")
            .candidates,
        view_choice
            .candidates
            .iter()
            .map(|handle| handle.0)
            .collect::<Vec<_>>()
    );
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([211; 16]),
        [211; 32],
        engine.card_pack().clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("opening root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
}

#[test]
fn opening_bottom_view_binds_unordered_hand_candidates() {
    let engine = pending_bottom();
    let player = projected_view(&engine, PlayerId(1));
    let mut reordered = player.view().clone();
    reordered
        .object_group
        .as_mut()
        .expect("bottom choice")
        .candidates
        .reverse();
    assert!(
        crate::PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            reordered,
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            player.decision_parent(),
        )
        .is_ok()
    );
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_group.options",
        |view| {
            let choice = view.object_group.as_mut().expect("bottom choice");
            choice.candidates[1] = choice.candidates[0];
        },
    );
}

#[test]
fn opening_bottom_rebinds_distinct_private_hand_candidates() {
    let engine = pending_bottom();
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_opening_bottom
        .as_ref()
        .expect("bottom choice");
    assert_eq!(choice.count, 1);
    assert_eq!(choice.candidates.len(), 3);
    assert!(
        choice
            .candidates
            .iter()
            .all(|handle| graph.recipient_hand.iter().any(|row| row.handle == *handle))
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent graph");
    assert!(opponent.pending);
    assert!(opponent.pending_opening_bottom.is_none());
    let mut wrong_count = graph.clone();
    wrong_count
        .pending_opening_bottom
        .as_mut()
        .expect("choice")
        .count = 2;
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([110; 16]),
            [110; 32],
            engine.pack.clone(),
            &wrong_count,
            &truth(&engine, &wrong_count)
        )
        .is_err()
    );
    let mut unbound = graph.clone();
    unbound
        .pending_opening_bottom
        .as_mut()
        .expect("choice")
        .candidates[0] = crate::AnalysisHandle(u64::MAX);
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([111; 16]),
            [111; 32],
            engine.pack.clone(),
            &unbound,
            &truth(&engine, &unbound)
        )
        .is_err()
    );
    let mut reordered = graph.clone();
    reordered
        .pending_opening_bottom
        .as_mut()
        .expect("choice")
        .candidates
        .reverse();
    assert!(
        MagicEngine::from_semantic_graph(
            MatchId([112; 16]),
            [112; 32],
            engine.pack.clone(),
            &reordered,
            &truth(&engine, &reordered)
        )
        .is_err()
    );
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([109; 16]),
        [109; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 108, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 109, bindings);
    let answers = original.pending_answers(64).expect("answers");
    assert_eq!(answers.choices.len(), 3);
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    for answer in &answers.choices {
        let actual = original
            .fork_after_answer(answer, 100_000)
            .expect("original answer");
        let hypothetical = rebuilt
            .fork_after_answer(answer, 100_000)
            .expect("root answer");
        let (
            SimulationTransition::Complete {
                position: actual, ..
            },
            SimulationTransition::Complete {
                position: hypothetical,
                ..
            },
        ) = (actual, hypothetical)
        else {
            panic!("bottoming did not complete")
        };
        assert_eq!(
            hypothetical
                .engine
                .semantic_reference_graph(viewer)
                .expect("root result"),
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("original result")
        );
    }
}
