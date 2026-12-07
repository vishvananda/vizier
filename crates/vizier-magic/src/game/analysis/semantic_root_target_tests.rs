//! Chooser-visible target decisions rebuilt without an authoritative cursor.
use super::*;

const ERHNAM: &str = "d48a38c9-3dcd-4c18-8840-1b057ede3ff0";
const ICY: &str = "3608f1f7-8dc5-4dd1-ae91-c830e1de9529";

#[test]
fn pending_activation_targets_build_an_independent_recipient_root() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let icy = pack.id_for_oracle(ICY).expect("Icy Manipulator");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([75; 16]),
        [75; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [(icy, viewer), (forest, viewer), (forest, PlayerId(2))]
                .into_iter()
                .map(|(definition, owner)| crate::PuzzleCard {
                    definition,
                    owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("engine");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(icy))
        .expect("source");
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: viewer,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let targets = graph.pending_targets.as_ref().expect("targets");
    let crate::SemanticPendingSubject::ActivatedAbility {
        source: handle,
        ability_ordinal: 0,
    } = targets.subject
    else {
        panic!("activated target subject")
    };
    assert!(graph.battlefield.iter().any(|row| row.handle == handle));
    assert!(
        targets
            .groups
            .iter()
            .any(|group| !group.legal_targets.is_empty())
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_targets.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([76; 16]),
        [76; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 75, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 76, bindings);
    assert_eq!(
        rebuilt.pending_answers(8).expect("root answers"),
        original.pending_answers(8).expect("original answers")
    );
    let answer = original
        .pending_answers(8)
        .expect("target answers")
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Targets(_)))
        .expect("target answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original target answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root target answer did not complete")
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

#[test]
fn pending_trigger_targets_build_an_independent_recipient_root() {
    let (mut engine, _, mut driver, _, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([63; 16]),
        crate::game::test_support::supported_playtest_pack(),
        &[BEARS],
        &[ERHNAM],
    );
    driver.finish_turn(&mut engine);
    let viewer = PlayerId(2);
    let pending = engine.pending_target_decision().expect("upkeep target");
    assert_eq!(pending.player, viewer);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let targets = graph.pending_targets.as_ref().expect("ability targets");
    assert_eq!(
        targets.subject,
        crate::SemanticPendingSubject::ResolutionAbility(
            graph
                .stack
                .iter()
                .find(|entry| entry.spell.is_none())
                .expect("ability")
                .object
        )
    );
    assert!(graph.stack.iter().any(|entry| {
        targets.subject == crate::SemanticPendingSubject::ResolutionAbility(entry.object)
            && entry.spell.is_none()
    }));
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([64; 16]),
        [64; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 63, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 64, bindings);
    assert_eq!(
        rebuilt.pending_answers(8).expect("root answers"),
        original.pending_answers(8).expect("original answers")
    );
    let answer = original
        .pending_answers(8)
        .expect("answers")
        .choices
        .into_iter()
        .find(|answer| matches!(&answer.kind, crate::SemanticDecisionKind::Targets(_)))
        .expect("target answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original trigger answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root trigger answer did not complete")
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

#[test]
fn pending_bolt_targets_build_an_independent_recipient_root() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([61; 16]),
        [61; 32],
        pack.clone(),
        [
            (viewer, vec![mountain, bolt, bolt]),
            (PlayerId(2), vec![mountain, bolt, bolt]),
        ],
        3,
    )
    .expect("engine");
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)));
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .expect("land");
    let spell = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(bolt))
        .expect("spell");
    let meta = |engine: &MagicEngine, id| MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(1),
        player: viewer,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let outcome = engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell });
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let targets = graph.pending_targets.as_ref().expect("targets");
    assert!(matches!(
        targets.subject,
        crate::SemanticPendingSubject::Cast(_)
    ));
    assert_eq!(targets.groups.len(), 1);
    assert!(
        targets.groups[0]
            .legal_targets
            .contains(&crate::SemanticReferenceTarget::Player(PlayerId(2)))
    );
    assert!(
        graph
            .recipient_hand
            .iter()
            .any(|card| targets.subject == crate::SemanticPendingSubject::Cast(card.handle))
    );
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_targets.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([62; 16]),
        [62; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 61, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 62, bindings);
    let answers = rebuilt.pending_answers(8).expect("root answers");
    assert_eq!(
        answers,
        original.pending_answers(8).expect("original answers")
    );
    let answer = answers
        .choices
        .iter()
        .find(|answer| matches!(&answer.kind, crate::SemanticDecisionKind::Targets(_)))
        .expect("target answer");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(answer, 1024)
        .expect("original answer")
    else {
        panic!("original target answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(answer, 1024)
        .expect("rebuilt answer")
    else {
        panic!("rebuilt target answer did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("rebuilt result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

#[test]
fn pending_bolt_keeps_legal_player_targets_when_the_second_seat_starts() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("Lightning Bolt");
    let players = [PlayerId(2), PlayerId(1)];
    let mut engine = MagicEngine::new_shuffled_pinned_scenario(
        MatchId([101; 16]),
        [101; 32],
        pack.clone(),
        crate::PinnedMatchDecks {
            main: players.map(|player| (player, vec![bolt; 40])),
            sideboards: players.map(|player| (player, vec![])),
        },
        &crate::PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 7,
            starting_life: [12, 11],
            ante: true,
            opening_permanents: vec![crate::PinnedOpeningPermanent {
                player: players[0],
                definition: pack
                    .id_for_oracle("ed85fa82-e4fa-434b-92a8-36b6075708d1")
                    .expect("Mox Ruby"),
            }],
        },
        Hash256([102; 32]),
    )
    .expect("second-seat scenario");
    let mut driver = crate::game::test_support::Driver::new();
    for player in players {
        driver.commit(&mut engine, player, MagicCommand::KeepOpeningHand);
    }
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(players[0])))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(999),
            actor: ActorId(2),
            player: players[0],
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: spell },
    );
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let graph = engine
        .semantic_reference_graph(players[0])
        .expect("target graph");
    assert_eq!(
        graph.pending_targets.as_ref().unwrap().groups[0].legal_targets,
        players.map(crate::SemanticReferenceTarget::Player)
    );
    let hypothesis = truth(&engine, &graph);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([103; 16]),
        [103; 32],
        pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("target enumeration does not invalidate the root");
    assert_eq!(
        root.semantic_reference_graph(players[0])
            .unwrap()
            .pending_targets,
        graph.pending_targets
    );
    let rebuilt = HypotheticalPosition::new(root, 103, bindings);
    let original = HypotheticalPosition::new(engine, 101, BTreeMap::new());
    assert_eq!(
        rebuilt.pending_answers(8).expect("rebuilt targets"),
        original.pending_answers(8).expect("original targets")
    );
    let decisions = rebuilt.decisions(8, 1_000_000).expect("target completions");
    assert!(!decisions.edges.is_empty(), "no completed target decision");
    // Candidate order is cosmetic; membership, multiplicity and group bounds
    // remain checked against production legality.
    for malformed in 0..3 {
        let mut invalid = graph.clone();
        let group = &mut invalid.pending_targets.as_mut().unwrap().groups[0];
        match malformed {
            0 => {
                group.legal_targets.pop();
            }
            1 => {
                group.legal_targets[1] = group.legal_targets[0];
            }
            _ => {
                group.maximum += 1;
            }
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([104; 16]),
                [104; 32],
                pack.clone(),
                &invalid,
                &hypothesis,
            )
            .is_err()
        );
    }
}
