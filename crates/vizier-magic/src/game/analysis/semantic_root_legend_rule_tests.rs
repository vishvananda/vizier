//! State-based choices retain their full live group, not a fabricated spell.
use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view_with_projection};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationTransition, ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone, Copy, Debug)]
enum Scene {
    Duplicate,
    Copy,
}

fn pending(scene: Scene, hidden_twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-legend-rule.jsonl"
            ))
            .expect("legend source fixture");
            CardPack::from_json_lines(&source).expect("typed legend pack")
        })
        .clone();
    let spell = match scene {
        Scene::Duplicate => "Legend Hero",
        Scene::Copy => "Legend Copy",
    };
    let hidden = if hidden_twin { "Mountain" } else { "Forest" };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            ("Legend Hero", PlayerId(1), ZoneKind::Battlefield),
            ("Legend Rival", PlayerId(1), ZoneKind::Battlefield),
            ("Legend Ordinary", PlayerId(2), ZoneKind::Battlefield),
            (spell, PlayerId(1), ZoneKind::Hand),
            (hidden, PlayerId(1), ZoneKind::Library),
            (hidden, PlayerId(2), ZoneKind::Library),
        ]
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_name(name).expect("definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([241; 16]), [242; 32], pack, &setup).expect("scene");
    let mut driver = Driver::new();
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    for _ in 0..8 {
        if let Some(choice) = engine.pending_object_choice_decision() {
            if engine.in_flight.as_ref().expect("cursor").subject
                == crate::game::in_flight::InFlightSubject::TurnBoundary
            {
                let restored = MagicEngine::from_serialization_record(
                    engine.card_pack().clone(),
                    engine.serialization_record(),
                )
                .expect("native legend checkpoint");
                assert_eq!(
                    restored.serialization_record(),
                    engine.serialization_record()
                );
                return engine;
            }
            assert!(matches!(scene, Scene::Copy), "{scene:?}: {choice:?}");
            let hero = choice
                .candidates
                .iter()
                .copied()
                .find(|object| {
                    engine.card_definition(*object) == engine.pack.id_for_name("Legend Hero")
                })
                .expect("copy target");
            driver.next_command = engine.pending_command_id().expect("copy command").0;
            let outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                choice.choose(hero).unwrap(),
                String::new(),
            );
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
                ),
                "{outcome:?}"
            );
            continue;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{scene:?}: {outcome:?}"
        );
    }
    panic!("legend choice did not suspend");
}

fn graph_and_bindings(
    engine: &MagicEngine,
) -> (crate::PlayerView, BTreeMap<crate::AnalysisHandle, ObjectId>) {
    let viewer = engine.pending_object_choice_decision().unwrap().player;
    let mut projection = ViewerProjection::for_player_view(viewer, 23);
    let player = try_projected_view_with_projection(engine, viewer, &mut projection)
        .expect("legend player view");
    let bindings = player
        .recipient()
        .graph()
        .battlefield
        .iter()
        .map(|row| {
            (
                row.handle,
                projection.resolve(row.handle.0).expect("public binding"),
            )
        })
        .collect();
    (player, bindings)
}

#[test]
fn legend_rule_roots_preserve_each_survivor_without_replaying_the_boundary() {
    super::umbra_armor::state_based_choices();
    for scene in [Scene::Duplicate, Scene::Copy] {
        let engine = pending(scene, false);
        let (player, native_bindings) = graph_and_bindings(&engine);
        let graph = player.recipient().graph();
        let choice = graph
            .pending_legend_rule
            .as_ref()
            .expect("state-based continuation");
        assert_eq!(choice.decision_player, PlayerId(1));
        assert_eq!(choice.candidates.len(), 2);
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.stack.is_empty());
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([243; 16]),
            [244; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("independent legend root");
        let checkpoint = MagicEngine::from_serialization_record(
            root.card_pack().clone(),
            root.serialization_record(),
        )
        .expect("independent legend checkpoint");
        assert_eq!(
            checkpoint.serialization_record(),
            root.serialization_record()
        );
        let (context, _) = Context::semantic_seed(&root, &bindings, PlayerId(1)).expect("context");
        assert_eq!(
            super::super::export(&root, &context).expect("reexport"),
            *graph
        );
        assert_eq!(
            root.objects_in(root.location(ZoneKind::Battlefield, None))
                .len(),
            4
        );
        assert!(
            root.objects_in(root.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                .is_empty()
        );
        let native = HypotheticalPosition::new(engine.clone(), 23, native_bindings);
        let rebuilt = HypotheticalPosition::new(root, 24, bindings);
        let answers = native.pending_answers(64).expect("native answers");
        assert_eq!(answers.choices.len(), 2);
        assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
        for answer in answers.choices {
            let actual = native
                .fork_after_answer(&answer, 100_000)
                .expect("native answer");
            let restored = rebuilt
                .fork_after_answer(&answer, 100_000)
                .expect("root answer");
            let (
                SimulationTransition::Complete {
                    position: actual, ..
                },
                SimulationTransition::Complete {
                    position: restored, ..
                },
            ) = (actual, restored)
            else {
                panic!("legend answer did not complete");
            };
            assert_eq!(
                restored
                    .engine
                    .objects_in(restored.engine.location(ZoneKind::Battlefield, None))
                    .len(),
                3
            );
            assert_eq!(
                restored
                    .engine
                    .objects_in(
                        restored
                            .engine
                            .location(ZoneKind::Graveyard, Some(PlayerId(1)))
                    )
                    .len(),
                1
            );
            assert_eq!(
                restored
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("root result"),
                actual
                    .engine
                    .semantic_reference_graph(PlayerId(1))
                    .expect("native result")
            );
        }
    }
}

#[test]
fn legend_rule_roots_hide_private_twins_and_reject_foreign_or_partial_groups() {
    let engine = pending(Scene::Duplicate, false);
    let twin = pending(Scene::Duplicate, true);
    let player = projected_view(&engine, PlayerId(1));
    let graph = player.recipient().graph();
    assert_eq!(
        graph,
        projected_view(&twin, PlayerId(1)).recipient().graph()
    );
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_legend_rule.is_none());
    assert!(opponent.view().object_choice.is_none());
    let rival = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == engine.pack.id_for_name("Legend Rival"))
        .expect("different legend")
        .handle;
    for mutation in 0..5 {
        let mut forged = graph.clone();
        let choice = forged.pending_legend_rule.as_mut().unwrap();
        match mutation {
            0 => {
                choice.candidates.pop();
            }
            1 => choice.candidates[1] = choice.candidates[0],
            2 => choice.candidates[1] = rival,
            3 => choice.decision_player = PlayerId(2),
            4 => choice.command_player = PlayerId(99),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([245; 16]),
                [246; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &forged),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
    super::assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_choice.options",
        |view| {
            view.object_choice
                .as_mut()
                .expect("legend choice")
                .candidates
                .reverse();
        },
    );
}

#[test]
fn legend_batch_roots_preserve_retained_answers_and_each_remaining_branch() {
    let mut engine = crate::game::legend_rule_tests::simultaneous::batch_pending(true);
    let mut driver = Driver::new();
    for answered in 0..4 {
        let viewer = engine.pending_object_choice_decision().unwrap().player;
        let (player, native_bindings) = graph_and_bindings(&engine);
        let graph = player.recipient().graph();
        let choice = graph
            .pending_legend_rule
            .as_ref()
            .expect("legend continuation");
        assert_eq!(choice.chosen.len(), answered);
        assert_eq!(
            player.view().object_choice.as_ref().unwrap().chosen.len(),
            answered
        );
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([243; 16]),
            [244; 32],
            engine.card_pack().clone(),
            graph,
            &truth(&engine, graph),
        )
        .expect("partial batch root");
        let (context, _) = Context::semantic_seed(&root, &bindings, viewer).unwrap();
        assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
        let native = HypotheticalPosition::new(engine.clone(), 23, native_bindings);
        let rebuilt = HypotheticalPosition::new(root, 24, bindings);
        let answers = native.pending_answers(64).unwrap();
        assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
        for answer in answers.choices {
            let SimulationTransition::Complete {
                position: actual, ..
            } = native.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("native answer")
            };
            let SimulationTransition::Complete {
                position: restored, ..
            } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("root answer")
            };
            assert_eq!(
                restored.engine.semantic_reference_graph(viewer).unwrap(),
                actual.engine.semantic_reference_graph(viewer).unwrap()
            );
        }
        if answered != 0 {
            super::assert_changed_decision_rejected(
                engine.card_pack(),
                &player,
                "decision.object_choice.options",
                |view| {
                    view.object_choice.as_mut().unwrap().chosen.clear();
                },
            );
            let mut forged = graph.clone();
            let chosen = &mut forged.pending_legend_rule.as_mut().unwrap().chosen;
            chosen.push(chosen[0]);
            assert!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([245; 16]),
                    [246; 32],
                    engine.pack.clone(),
                    &forged,
                    &truth(&engine, &forged)
                )
                .is_err()
            );
        }
        let pending = engine.pending_object_choice_decision().unwrap();
        driver.next_command = engine.pending_command_id().unwrap().0;
        let outcome = driver.submit(
            &mut engine,
            viewer,
            pending.choose(pending.candidates[0]).unwrap(),
            String::new(),
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(engine.pending_object_choice_decision().is_none());
}
