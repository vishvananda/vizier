//! Concealed prior selections remain root guesses, including optional counts.
use super::projected_view;
use crate::{
    HypotheticalPosition, SemanticConcealedGroupAnswer, SimulationError, SimulationTransition,
};
use std::collections::BTreeMap;
use vizier_core::PlayerId;

#[path = "semantic_root_multiplayer_group_fixture.rs"]
mod fixture;
#[path = "semantic_root_multiplayer_placement_tests.rs"]
mod placements;
use fixture::{choose, hypothesis, pending, root};

#[test]
fn multiplayer_hand_prefixes_hide_selected_identities_and_optional_counts() {
    for (name, selections) in [
        ("Pox", vec![vec![0], vec![1], vec![2]]),
        (
            "Mind Bomb",
            vec![vec![], vec![0], vec![1, 2], vec![0, 1, 2]],
        ),
    ] {
        let mut expected = None;
        for twin in [false, true] {
            for slots in &selections {
                let mut engine = pending(name, twin, false);
                choose(&mut engine, slots);
                let view = projected_view(&engine, PlayerId(2));
                let graph = view.recipient().graph();
                let choice = graph
                    .pending_object_group
                    .as_ref()
                    .expect("second player choice");
                assert!(choice.prior.is_empty(), "foreign answer is not a fact");
                assert_eq!(choice.candidates.len(), 3);
                if let Some(expected) = &expected {
                    assert_eq!(&view, expected, "{name} {slots:?}");
                } else {
                    expected = Some(view.clone());
                }
                let truth = hypothesis(&engine, graph);
                assert_eq!(truth.concealed_group_answers.len(), 1);
                root(&engine, graph, &truth).expect("explicit private prefix");
            }
        }
    }
}

#[test]
fn multiplayer_prefix_roots_continue_every_current_answer_and_checkpoint() {
    for name in ["Balance", "Pox", "Mind Bomb", "Eureka"] {
        let mut engine = pending(name, false, false);
        choose(&mut engine, &[0]);
        if name == "Balance" {
            choose(&mut engine, &[0]);
        }
        let viewer = engine.pending_object_group_decision().unwrap().player;
        assert_eq!(viewer, PlayerId(2));
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let (rebuilt, bindings) =
            root(&engine, &graph, &hypothesis(&engine, &graph)).expect("prefix root");
        let restored = crate::MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let original = HypotheticalPosition::new(engine, 50, BTreeMap::new());
        let rebuilt = HypotheticalPosition::new(rebuilt, 51, bindings);
        let restored = HypotheticalPosition::new(restored, 52, BTreeMap::new());
        let answers = original.pending_answers(64).unwrap();
        assert!(answers.complete);
        assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
        assert_eq!(restored.pending_answers(64).unwrap(), answers);
        for answer in answers.choices {
            let mut results = Vec::new();
            for position in [&original, &rebuilt, &restored] {
                let SimulationTransition::Complete { position, .. } =
                    position.fork_after_answer(&answer, 100_000).unwrap()
                else {
                    panic!("multiplayer answer {name}")
                };
                results.push(position);
            }
            for viewer in [PlayerId(1), PlayerId(2)] {
                let expected = results[0]
                    .engine
                    .semantic_reference_graph(viewer)
                    .expect("native result graph");
                for result in &results[1..] {
                    assert_eq!(
                        result
                            .engine
                            .semantic_reference_graph(viewer)
                            .expect("rebound result graph"),
                        expected,
                        "{name}"
                    );
                }
            }
        }
    }
}

#[test]
fn concealed_prefix_requires_explicit_guesses_and_validates_slots_counts_and_owner() {
    for name in ["Pox", "Mind Bomb"] {
        let mut engine = pending(name, false, false);
        choose(&mut engine, &[0]);
        let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
        let truth = hypothesis(&engine, &graph);
        let mut missing = truth.clone();
        missing.concealed_group_answers.clear();
        assert!(matches!(
            root(&engine, &graph, &missing),
            Err(SimulationError::IncompleteKnowledge)
        ));
        for seed in [[35; 32], [36; 32]] {
            missing.concealed_group_seed = Some(seed);
            let first = root(&engine, &graph, &missing).expect("explicit broad proposal");
            let second = root(&engine, &graph, &missing).expect("repeat proposal");
            assert_eq!(
                first.0.serialization_record(),
                second.0.serialization_record()
            );
        }
        let malformed = [
            SemanticConcealedGroupAnswer {
                player: PlayerId(2),
                hand_slots: vec![0],
            },
            SemanticConcealedGroupAnswer {
                player: PlayerId(1),
                hand_slots: vec![99],
            },
            SemanticConcealedGroupAnswer {
                player: PlayerId(1),
                hand_slots: vec![0, 0],
            },
            SemanticConcealedGroupAnswer {
                player: PlayerId(1),
                hand_slots: vec![0, 1, 2, 3],
            },
        ];
        for answer in malformed {
            let mut invalid = truth.clone();
            invalid.concealed_group_answers.insert(0, answer);
            assert!(
                matches!(
                    root(&engine, &graph, &invalid),
                    Err(SimulationError::InvalidHypothesis)
                ),
                "{name}"
            );
        }
        let mut invalid = truth.clone();
        invalid
            .concealed_group_answers
            .insert(1, truth.concealed_group_answers[&0].clone());
        assert!(matches!(
            root(&engine, &graph, &invalid),
            Err(SimulationError::InvalidHypothesis)
        ));
        if name == "Pox" {
            let mut invalid = truth.clone();
            invalid
                .concealed_group_answers
                .get_mut(&0)
                .unwrap()
                .hand_slots
                .clear();
            assert!(matches!(
                root(&engine, &graph, &invalid),
                Err(SimulationError::InvalidHypothesis)
            ));
        }
    }
}

#[test]
fn public_balance_history_remains_bound_when_foreign_hand_answer_is_concealed() {
    let mut engine = pending("Balance", false, false);
    choose(&mut engine, &[0]);
    choose(&mut engine, &[0]);
    let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
    let prior = &graph.pending_object_group.as_ref().unwrap().prior;
    assert_eq!(prior.len(), 1);
    assert_eq!(prior[0].decision_player, PlayerId(1));
    assert_eq!(
        prior[0].kind,
        crate::ObjectGroupChoiceKind::SacrificePermanents
    );
    let truth = hypothesis(&engine, &graph);
    assert_eq!(
        truth
            .concealed_group_answers
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [1]
    );
    root(&engine, &graph, &truth).expect("public then concealed history");
    for wrong in [PlayerId(2), PlayerId(99)] {
        let mut forged = graph.clone();
        forged.pending_object_group.as_mut().unwrap().prior[0].decision_player = wrong;
        assert!(root(&engine, &forged, &truth).is_err());
    }
    let mut forged = graph.clone();
    forged.pending_object_group.as_mut().unwrap().prior.clear();
    assert!(root(&engine, &forged, &truth).is_err());
}

#[test]
fn eureka_commits_each_entry_before_the_next_players_choice() {
    let mut engine = pending("Eureka", false, false);
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let initial_count = engine.objects_in(battlefield).len();
    for round in 0..2 {
        assert_eq!(
            engine.pending_object_group_decision().unwrap().player,
            PlayerId(1)
        );
        choose(&mut engine, &[0]);
        let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
        let truth = hypothesis(&engine, &graph);
        assert!(truth.concealed_group_answers.is_empty());
        assert!(
            graph
                .pending_object_group
                .as_ref()
                .unwrap()
                .prior
                .is_empty()
        );
        assert_eq!(
            engine.objects_in(battlefield).len(),
            initial_count + 2 * round + 1
        );
        root(&engine, &graph, &truth)
            .expect("prior player already put a card onto the battlefield");
        assert_eq!(
            engine
                .pending_object_group_decision()
                .unwrap()
                .candidates
                .len(),
            3 - round
        );
        choose(&mut engine, &[0]);
        assert_eq!(
            engine.objects_in(battlefield).len(),
            initial_count + 2 * round + 2
        );
        assert!(
            engine
                .in_flight
                .as_ref()
                .unwrap()
                .object_group_selections
                .is_empty()
        );
        let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
        assert!(
            graph
                .pending_object_group
                .as_ref()
                .unwrap()
                .prior
                .is_empty()
        );
        root(&engine, &graph, &hypothesis(&engine, &graph)).expect("fresh round");
    }
    choose(&mut engine, &[]);
    choose(&mut engine, &[]);
    assert!(engine.in_flight.is_none());
}

#[test]
fn multiplayer_discard_placement_rebinds_a_concealed_foreign_hand_answer() {
    for name in ["Pox", "Mind Bomb"] {
        let mut engine = pending(name, false, true);
        choose(&mut engine, &[0]);
        choose(&mut engine, &[0]);
        let view = projected_view(&engine, PlayerId(2));
        let graph = view.recipient().graph();
        let placement = graph
            .pending_discard_placement
            .as_ref()
            .expect("Leng placement");
        assert_eq!(placement.prior.len(), 1);
        assert_eq!(placement.prior[0].decision_player, PlayerId(2));
        root(&engine, graph, &hypothesis(&engine, graph)).expect("presented placement root");
        // Simulation answers use their native graph's own reference namespace.
        let graph = engine
            .semantic_reference_graph(PlayerId(2))
            .expect("native placement graph");
        let (rebuilt, bindings) = root(&engine, &graph, &hypothesis(&engine, &graph))
            .expect("multiplayer placement root");
        let original = HypotheticalPosition::new(engine, 50, BTreeMap::new());
        let rebuilt = HypotheticalPosition::new(rebuilt, 51, bindings);
        let answers = original.pending_answers(16).unwrap();
        assert!(answers.complete);
        assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
        for answer in answers.choices {
            let SimulationTransition::Complete {
                position: actual, ..
            } = original.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("native placement")
            };
            let SimulationTransition::Complete {
                position: rebound, ..
            } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("rebound placement")
            };
            let actual = finish_public_groups(actual);
            let rebound = finish_public_groups(rebound);
            for player in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    actual
                        .engine
                        .semantic_reference_graph(player)
                        .expect("native completed placement"),
                    rebound
                        .engine
                        .semantic_reference_graph(player)
                        .expect("rebound completed placement"),
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn revealed_foreign_hand_does_not_reveal_its_buffered_answer() {
    for name in ["Pox", "Mind Bomb"] {
        let selections = match name {
            "Pox" => vec![vec![0], vec![1], vec![2]],
            "Mind Bomb" => vec![vec![], vec![0], vec![1, 2], vec![0, 1, 2]],
            _ => unreachable!(),
        };
        let mut expected = None;
        for slots in selections {
            let mut engine = fixture::revealed(name);
            choose(&mut engine, &slots);
            let view = projected_view(&engine, PlayerId(2));
            let graph = view.recipient().graph();
            assert_eq!(graph.visible_other_hands.len(), 3);
            assert!(
                graph
                    .pending_object_group
                    .as_ref()
                    .unwrap()
                    .prior
                    .is_empty()
            );
            if let Some(expected) = &expected {
                assert_eq!(&view, expected, "{name}");
            } else {
                expected = Some(view.clone());
            }
            root(&engine, graph, &hypothesis(&engine, graph))
                .expect("known hand, concealed answer");
        }
    }
}

// Prove every intermediate PlayerView root before continuing a public sacrifice.
fn finish_public_groups(mut position: HypotheticalPosition) -> HypotheticalPosition {
    for _ in 0..16 {
        if position.engine.in_flight.is_none() {
            return position;
        }
        let viewer = position
            .engine
            .pending_object_group_decision()
            .map(|choice| choice.player)
            .or_else(|| {
                position
                    .engine
                    .pending_discard_placement_decision()
                    .map(|choice| choice.player)
            })
            .unwrap();
        let graph = position
            .engine
            .semantic_reference_graph(viewer)
            .expect("every intermediate recipient continuation");
        let (rebuilt, _) = root(
            &position.engine,
            &graph,
            &hypothesis(&position.engine, &graph),
        )
        .expect("independent intermediate PlayerView root");
        // Search positions intentionally discard their event journal. Prove
        // checkpoint replay on the independently rebuilt production engine;
        // the compliance audit also checkpoints each checked native stage.
        let restored = crate::MagicEngine::from_serialization_record(
            rebuilt.pack.clone(),
            rebuilt.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            rebuilt.serialization_record()
        );
        let answers = position
            .pending_answers(64)
            .expect("remaining public group");
        assert!(answers.complete);
        let answer = answers.choices.first().expect("public sacrifice answer");
        let SimulationTransition::Complete { position: next, .. } =
            position.fork_after_answer(answer, 100_000).unwrap()
        else {
            panic!("public group continuation")
        };
        position = next;
    }
    panic!("multiplayer resolution did not finish");
}
