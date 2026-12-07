use super::*;
/// Families in a graph the root constructor may not yet build.
fn features(graph: &crate::SemanticReferenceGraph) -> Vec<&'static str> {
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards));
    let mut found = Vec::new();
    if graph.pending {
        found.push("pending decision");
    }
    if graph
        .stack
        .iter()
        .any(|entry| entry.references.triggered.is_some())
    {
        found.push("triggered stack ability");
    }
    if rows.clone().any(|row| {
        row.relations.iter().any(|relation| {
            !matches!(
                relation.kind,
                crate::state::RelationKind::CombatOpponent
                    | crate::state::RelationKind::CombatBandmate
            )
        })
    }) {
        found.push("stored relation");
    }
    if rows.clone().any(|row| !row.designations.is_empty()) {
        found.push("object designation");
    }
    if rows
        .clone()
        .any(|row| row.representation.card_definition().is_none())
    {
        found.push("token");
    }
    if graph
        .snapshots
        .iter()
        .any(|snapshot| matches!(snapshot.incarnation, SemanticIncarnation::Present(_)))
    {
        found.push("live snapshot");
    }
    if graph
        .players
        .iter()
        .any(|player| !player.designations.is_empty())
    {
        found.push("player designation");
    }
    found
}

fn assert_cleanup_continuation(
    engine: &MagicEngine,
    presented: &crate::PlayerView,
    reconstructed: &HypotheticalPosition,
    pack: &CardPack,
    viewer: PlayerId,
    game: u8,
) {
    let graph = presented.recipient().graph();
    assert_changed_decision_rejected(
        pack,
        presented,
        "decision.cleanup_discard.options",
        |view| {
            let candidates = &mut view
                .object_group
                .as_mut()
                .expect("cleanup choice")
                .candidates;
            candidates[1] = candidates[0];
        },
    );
    let mut forged = graph.clone();
    forged
        .pending_cleanup_discard
        .as_mut()
        .expect("cleanup continuation")
        .count += 1;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([202; 16]),
            [203; 32],
            engine.pack.clone(),
            &forged,
            &truth(engine, graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)));
    let presented_hand = presented
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(viewer))
        .expect("presented hand");
    let original_bindings = presented_hand
        .cards
        .iter()
        .zip(hand)
        .map(|(card, object)| (crate::AnalysisHandle(card.handle), *object))
        .collect();
    let original = HypotheticalPosition::new(engine.clone(), u64::from(game), original_bindings);
    let answers = original.pending_answers(64).expect("cleanup answers");
    assert_eq!(
        reconstructed.pending_answers(64).expect("root answers"),
        answers
    );
    let answer = answers.choices.first().expect("discard option");
    let actual = original
        .fork_after_answer(answer, 100_000)
        .expect("cleanup resume");
    let hypothetical = reconstructed
        .fork_after_answer(answer, 100_000)
        .expect("root cleanup resume");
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
        panic!("cleanup answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("actual result")
    );
}

fn audit_random_game_with_decks(
    game: u8,
    pack: &CardPack,
    first_deck: &[&str],
    second_deck: &[&str],
    audit_stride: usize,
) -> u32 {
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut tally = BTreeMap::<String, u32>::new();
    let mut rebuilt = 0;
    let mut cleanup_resumed = 0;
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([game.wrapping_add(1); 16]),
        [game.wrapping_add(90); 32],
        pack.clone(),
        [
            (PlayerId(1), deck(first_deck)),
            (PlayerId(2), deck(second_deck)),
        ],
        7,
    )
    .expect("engine");
    let mut position = HypotheticalPosition::new(engine, u64::from(game), BTreeMap::new());
    let mut state = u64::from(game) * 7919 + 1;
    for step in 0..300 {
        if position.terminal().is_some() {
            break;
        }
        let viewers = if step % audit_stride == 0 {
            &[PlayerId(1), PlayerId(2)][..]
        } else {
            &[]
        };
        for viewer in viewers.iter().copied() {
            let engine = &position.engine;
            // Audit the graph the client actually receives, not a separate
            // semantic projection with its own handle-allocation order.
            let presented = try_projected_view(engine, viewer).unwrap_or_else(|error| {
                panic!(
                    "game {game} step {step}: recipient {viewer:?} has no player view: {error:?}; stage={:?}",
                    engine.in_flight.as_ref().map(|cursor| &cursor.stage)
                )
            });
            let graph = presented.recipient().graph();
            match MagicEngine::from_semantic_graph_with_bindings(
                MatchId([200; 16]),
                [201; 32],
                engine.pack.clone(),
                graph,
                &truth(engine, graph),
            ) {
                Ok((root, bindings)) => {
                    let (context, _) =
                        super::super::super::simulation_actions::Context::semantic_seed(
                            &root, &bindings, viewer,
                        )
                        .expect("bound root context");
                    assert_eq!(
                        super::super::export(&root, &context).expect("bound root graph"),
                        *graph,
                        "game {game}"
                    );
                    if graph.pending_cleanup_discard.is_some() {
                        assert_cleanup_continuation(
                            engine,
                            &presented,
                            &HypotheticalPosition::new(root, u64::from(game) + 1, bindings),
                            pack,
                            viewer,
                            game,
                        );
                        cleanup_resumed += 1;
                    }
                    rebuilt += 1;
                }
                Err(error) => {
                    let chooser_is_viewer = engine.in_flight.as_ref().is_some_and(|cursor| {
                        engine.decision_authority(cursor.decision_player) == Some(viewer)
                    });
                    let private_wait = graph.pending && graph.pending_continuation_count() == 0;
                    assert!(
                        !chooser_is_viewer
                            && private_wait
                            && error == crate::SimulationError::IncompleteKnowledge,
                        "game {game} step {step}: recipient {viewer:?} could not rebuild its player view: {error:?}; stage={:?}",
                        engine.in_flight.as_ref().map(|cursor| &cursor.stage)
                    );
                    let stage_name = engine
                        .in_flight
                        .as_ref()
                        .map_or_else(|| "None".to_owned(), |cursor| format!("{:?}", cursor.stage));
                    *tally
                        .entry(format!(
                            "root {error:?} {:?} viewer={viewer:?} chooser_is_viewer={} stage={}",
                            features(graph),
                            chooser_is_viewer,
                            stage_name.split(['(', '{']).next().unwrap_or("unknown")
                        ))
                        .or_default() += 1;
                }
            }
        }
        let Ok(actions) = position.legal_actions(64) else {
            *tally.entry("actions unavailable".to_owned()).or_default() += 1;
            break;
        };
        if actions.actions.is_empty() {
            break;
        }
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        // Prefer anything but passing, so games reach spells, auras,
        // activations and combat.
        let active = actions
            .actions
            .iter()
            .enumerate()
            .filter(|(_, action)| {
                !matches!(
                    action.kind,
                    crate::SimulationActionKind::Pass
                        | crate::SimulationActionKind::CancelPayment
                        | crate::SimulationActionKind::CancelTarget
                )
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let draw = usize::try_from(state >> 33).expect("index");
        let index = if active.is_empty() || draw % 5 == 0 {
            draw % actions.actions.len()
        } else {
            active[draw % active.len()]
        };
        let kind = format!("{:?}", actions.actions[index].kind);
        *tally
            .entry(format!(
                "action {}",
                kind.split(['(', ' ', '{']).next().unwrap_or("")
            ))
            .or_default() += 1;
        let Ok(SimulationTransition::Complete { position: next, .. }) =
            position.fork_after(&actions.actions[index], 1_000_000)
        else {
            *tally.entry("transition stopped".to_owned()).or_default() += 1;
            break;
        };
        position = next;
    }
    eprintln!("rebuilt {rebuilt}");
    for (reason, count) in &tally {
        eprintln!("{count:>5} {reason}");
    }
    assert!(rebuilt > 0);
    cleanup_resumed
}

fn audit_random_game(game: u8) {
    let pack = crate::game::test_support::supported_playtest_pack();
    audit_random_game_with_decks(game, &pack, RED_GREEN, WHITE_GREEN, 3);
}

fn supported_pack() -> &'static CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        // Both seeded games use these fixed decks. Compile their unchanged
        // Oracle rows instead of thousands of cards neither game can reach.
        // Keep every step, both viewers and every accepted-root comparison.
        let required = EXPANSION_RED_GREEN
            .iter()
            .chain(EXPANSION_WHITE_GREEN)
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        let mut found = std::collections::BTreeSet::new();
        let rows = SUPPORTED
            .lines()
            .filter(|line| {
                let source: serde_json::Value = serde_json::from_str(line).expect("Oracle row");
                let oracle = source["oracle_id"].as_str().expect("Oracle identity");
                if required.contains(oracle) {
                    found.insert(oracle.to_owned());
                    true
                } else {
                    false
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            found
                .iter()
                .map(String::as_str)
                .collect::<std::collections::BTreeSet<_>>(),
            required,
            "every card in both decks must retain its canonical Oracle row"
        );
        assert_eq!(rows.len(), required.len(), "duplicate Oracle rows");
        CardPack::from_json_lines(&rows.join("\n")).expect("deck pack")
    })
}

// Keep all four seeded games and every audited decision. Separate test cases
// give each game the ordinary per-test budget without reducing total coverage.
#[test]
fn random_games_rebuild_every_accepted_root_exactly() {
    audit_random_game(0);
}

#[test]
fn random_game_1_rebuilds_every_accepted_root_exactly() {
    audit_random_game(1);
}

#[test]
fn random_game_2_rebuilds_every_accepted_root_exactly() {
    audit_random_game(2);
}

#[test]
fn random_game_3_rebuilds_every_accepted_root_exactly() {
    audit_random_game(3);
}

#[test]
fn expansion_game_rebuilds_every_accepted_root_exactly() {
    assert!(
        audit_random_game_with_decks(
            4,
            supported_pack(),
            EXPANSION_RED_GREEN,
            EXPANSION_WHITE_GREEN,
            1
        ) > 0
    );
}

#[test]
fn expansion_game_5_rebuilds_every_accepted_root_exactly() {
    assert!(
        audit_random_game_with_decks(
            5,
            supported_pack(),
            EXPANSION_WHITE_GREEN,
            EXPANSION_RED_GREEN,
            1
        ) > 0
    );
}
