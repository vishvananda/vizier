//! Evaluated library windows retain typed answers and committed prefixes.
use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::{projected_view, truth, try_projected_view_with_projection};
use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, CardPack, HypotheticalPosition, MagicCommand, MagicEngine, MagicOutcome,
    PuzzleCard, PuzzleSetup, SemanticDecisionAnswer, SemanticDecisionKind, SemanticReferenceGraph,
    SimulationTransition, ViewerProjection,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone, Copy, Debug)]
enum Scene {
    DrawScryThree,
    DrawScry,
    GuardedScry,
    GuardedDrawScry,
    Explore,
}

fn pending(scene: Scene, hidden_twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            CardPack::from_json_lines(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-library-inspection.jsonl"
            )))
            .expect("generic inspection pack")
        })
        .clone();
    let source = match scene {
        Scene::DrawScryThree => "Inspection Draw Scry Three",
        Scene::DrawScry => "Inspection Draw Scry",
        Scene::GuardedScry => "Inspection Guarded Scry",
        Scene::GuardedDrawScry => "Inspection Guarded Draw Scry",
        Scene::Explore => "Inspection Explorer",
    };
    let hidden = if hidden_twin { "Mountain" } else { "Forest" };
    let top = if matches!(scene, Scene::Explore) {
        "Inspection Hidden Creature"
    } else {
        "Inspection Island"
    };
    let mut cards = vec![(source, PlayerId(1), ZoneKind::Hand)];
    cards.extend(
        [hidden, "Forest", "Forest", "Mountain", top]
            .map(|name| (name, PlayerId(1), ZoneKind::Library)),
    );
    cards.push((hidden, PlayerId(2), ZoneKind::Library));
    if matches!(scene, Scene::GuardedScry | Scene::GuardedDrawScry) {
        cards.extend([("Inspection Island", PlayerId(1), ZoneKind::Battlefield); 3]);
    }
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: cards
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
        MagicEngine::new_puzzle(MatchId([231; 16]), [232; 32], pack, &setup).expect("scene");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    if matches!(scene, Scene::GuardedScry | Scene::GuardedDrawScry) {
        for source in engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .to_vec()
        {
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ActivateManaAbility {
                    activation: crate::ManaAbilityActivation {
                        source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
        }
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..8 {
        if engine.pending_object_group_decision().is_some() {
            let restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .expect("native inspection checkpoint");
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            return engine;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{scene:?}: {outcome:?}"
        );
    }
    panic!("inspection did not suspend");
}

pub(super) fn graph_and_bindings(
    engine: &MagicEngine,
) -> (SemanticReferenceGraph, BTreeMap<AnalysisHandle, ObjectId>) {
    graph_and_bindings_for(engine, PlayerId(1))
}

pub(super) fn graph_and_bindings_for(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> (SemanticReferenceGraph, BTreeMap<AnalysisHandle, ObjectId>) {
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = try_projected_view_with_projection(engine, viewer, &mut projection).unwrap_or_else(
        |error| {
            let cursor = engine.in_flight.as_ref().expect("cursor");
            let rebuilt = crate::game::resolution_evaluation::rebuild_library_choice_prefix(
                engine,
                cursor.subject.object(),
                cursor.decision_player,
                &cursor.object_group_selections,
            );
            panic!("inspection view: {error:?}; cursor: {cursor:?}; rebuilt: {rebuilt:?}");
        },
    );
    let graph = view.recipient().graph().clone();
    let bindings = graph
        .battlefield
        .iter()
        .map(|row| row.handle)
        .chain(graph.stack.iter().map(|row| row.object))
        .chain(graph.recipient_hand.iter().map(|row| row.handle))
        .chain(graph.visible_library.iter().map(|row| row.handle))
        .chain(
            graph
                .pending_object_choice
                .iter()
                .flat_map(|choice| choice.inspected.iter().map(|row| row.handle)),
        )
        .chain(
            graph
                .pending_object_group
                .iter()
                .flat_map(|choice| choice.inspected.iter().map(|row| row.handle)),
        )
        .chain(
            graph
                .zones
                .iter()
                .flat_map(|zone| zone.cards.iter().map(|row| row.handle)),
        )
        .map(|handle| {
            (
                handle,
                projection.resolve(handle.0).expect("native binding"),
            )
        })
        .collect();
    (graph, bindings)
}

pub(super) fn independent(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> HypotheticalPosition {
    independent_from(engine, graph, &truth(engine, graph))
}

/// `independent` with the true hidden facts that `actual` states.
pub(super) fn independent_from(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    actual: &crate::SemanticRootHypothesis,
) -> HypotheticalPosition {
    let view = projected_view(engine, graph.viewer);
    let decks = engine
        .participating_players()
        .into_iter()
        .map(|owner| {
            (
                owner,
                engine
                    .state
                    .objects()
                    .iter()
                    .filter_map(|(object, _)| {
                        (engine.owner(object) == Some(owner))
                            .then(|| engine.card_definition(object))
                            .flatten()
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    for seed in [[237; 32], [238; 32]] {
        let hypothesis = crate::sample_root_hypothesis(
            engine.card_pack(),
            graph,
            view.recipient().knowledge(),
            view.recipient().rights(),
            &decks,
            seed,
        )
        .expect("sampled inspection world");
        assert_eq!(&hypothesis.rights, view.recipient().rights());
        let (sample, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([239; 16]),
            seed,
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .expect("sampled inspection root");
        let (context, _) = Context::semantic_seed(&sample, &bindings, graph.viewer).unwrap();
        assert_eq!(super::super::export(&sample, &context).unwrap(), *graph);
    }
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([233; 16]),
        [234; 32],
        engine.card_pack().clone(),
        graph,
        actual,
    )
    .expect("independent inspection root");
    let (context, _) = Context::semantic_seed(&root, &bindings, graph.viewer).expect("context");
    assert_eq!(
        super::super::export(&root, &context).expect("root export"),
        *graph
    );
    HypotheticalPosition::new(root, 2, bindings)
}

pub(super) fn answer(
    position: &HypotheticalPosition,
    graph: &SemanticReferenceGraph,
    objects: Vec<AnalysisHandle>,
) -> HypotheticalPosition {
    let answer = SemanticDecisionAnswer {
        player: graph.viewer,
        kind: SemanticDecisionKind::Objects {
            kind: graph.pending_object_group.as_ref().expect("group").kind,
            objects,
        },
    };
    let SimulationTransition::Complete { position, .. } = position
        .fork_after_answer(&answer, 100_000)
        .expect("inspection answer")
    else {
        panic!("inspection answer did not finish its boundary");
    };
    position
}

pub(super) fn assert_parity(native: &HypotheticalPosition, rebuilt: &HypotheticalPosition) {
    let viewer = PlayerId(1);
    assert_eq!(
        rebuilt
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        native
            .engine
            .semantic_reference_graph(viewer)
            .expect("native result"),
    );
}

#[test]
fn evaluated_scry_restores_both_stages_without_repeating_draws() {
    super::entry_mill::entry_mill_choice_roots_preserve_new_old_and_decline();
    for scene in [Scene::DrawScryThree, Scene::DrawScry] {
        assert_scry_roundtrips(scene);
    }
}

#[test]
fn payment_guarded_scry_restores_branch_cursor_and_committed_draws() {
    for scene in [Scene::GuardedScry, Scene::GuardedDrawScry] {
        assert_scry_roundtrips(scene);
        let engine = pending(scene, false);
        let twin = pending(scene, true);
        let (graph, _) = graph_and_bindings(&engine);
        assert_eq!(graph, graph_and_bindings(&twin).0);
        independent(&twin, &graph);
        let opponent = projected_view(&engine, PlayerId(2));
        assert!(opponent.recipient().graph().visible_library.is_empty());
        assert!(opponent.recipient().graph().pending_object_group.is_none());
        for mutation in 0..4 {
            let mut forged = engine.clone();
            let cursor = &mut forged
                .in_flight
                .as_mut()
                .unwrap()
                .evaluation
                .as_mut()
                .unwrap()
                .continuation
                .cursor;
            assert!(!cursor.frames.is_empty());
            match mutation {
                0 => cursor.frames.clear(),
                1 => cursor.frames.last_mut().unwrap().next += 1,
                2 => cursor.root_next = 0,
                3 => cursor.complete = true,
                _ => unreachable!(),
            }
            let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
            assert!(
                try_projected_view_with_projection(&forged, PlayerId(1), &mut projection).is_err(),
                "forged conditional cursor {mutation} admitted"
            );
        }
    }
}

fn assert_scry_roundtrips(scene: Scene) {
    let engine = pending(scene, false);
    let (graph, bindings) = graph_and_bindings(&engine);
    let choice = graph.pending_object_group.as_ref().expect("scry");
    let expected_window = if matches!(scene, Scene::DrawScry) {
        2
    } else {
        3
    };
    assert_eq!(graph.visible_library.len(), expected_window);
    assert_eq!(choice.candidates.len(), expected_window);
    assert!(choice.prior.is_empty());
    let expected_hand = usize::from(!matches!(scene, Scene::GuardedScry));
    assert_eq!(graph.recipient_hand.len(), expected_hand);
    let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
    let rebuilt = independent(&engine, &graph);
    assert_eq!(
        native.pending_answers(64).unwrap(),
        rebuilt.pending_answers(64).unwrap()
    );
    for count in [0, expected_window - 1, expected_window] {
        let selected = choice.candidates[..count].to_vec();
        let mut actual = answer(&native, &graph, selected.clone());
        let mut restored = answer(&rebuilt, &graph, selected);
        assert_parity(&actual, &restored);
        if actual.engine.pending_object_group_decision().is_some() {
            let (next, next_bindings) = graph_and_bindings(&actual.engine);
            let next_choice = next.pending_object_group.as_ref().unwrap();
            assert_eq!(next_choice.prior.len(), 1);
            assert_eq!(next.visible_library.len(), expected_window);
            let mut ordered = next_choice.candidates.clone();
            ordered.reverse();
            restored = answer(&independent(&actual.engine, &next), &next, ordered.clone());
            actual = answer(
                &HypotheticalPosition::new(*actual.engine, 1, next_bindings),
                &next,
                ordered,
            );
            assert_parity(&actual, &restored);
        }
        assert!(restored.engine.pending_object_group_decision().is_none());
        assert!(
            restored
                .engine
                .semantic_reference_graph(PlayerId(1))
                .unwrap()
                .visible_library
                .is_empty()
        );
        assert_eq!(
            restored
                .engine
                .objects_in(restored.engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .len(),
            expected_hand,
        );
        assert_eq!(
            restored
                .engine
                .objects_in(
                    restored
                        .engine
                        .location(ZoneKind::Library, Some(PlayerId(1)))
                )
                .len(),
            5 - expected_hand,
        );
    }
}

#[test]
fn evaluated_explore_preserves_its_reveal_and_counter_without_reapplication() {
    let engine = pending(Scene::Explore, false);
    let (graph, bindings) = graph_and_bindings(&engine);
    assert_eq!(graph.visible_library.len(), 1);
    let explorer = graph
        .battlefield
        .iter()
        .find(|row| {
            row.representation.card_definition()
                == engine.card_pack().id_for_name("Inspection Explorer")
        })
        .unwrap();
    assert_eq!(
        explorer
            .counters
            .values()
            .map(|amount| amount.get())
            .collect::<Vec<_>>(),
        vec![1]
    );
    let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
    let root = independent(&engine, &graph);
    let choice = graph.pending_object_group.as_ref().unwrap();
    for objects in [vec![], choice.candidates.clone()] {
        let actual = answer(&native, &graph, objects.clone());
        let restored = answer(&root, &graph, objects);
        assert_parity(&actual, &restored);
        let result = restored
            .engine
            .semantic_reference_graph(PlayerId(1))
            .unwrap();
        assert_eq!(result.battlefield[0].counters, explorer.counters);
        assert!(result.pending_object_group.is_none());
    }
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert_eq!(opponent.recipient().graph().visible_library.len(), 1);
}

#[test]
fn evaluated_scry_hides_other_cards_and_rejects_forged_window_history() {
    let mut engine = pending(Scene::DrawScryThree, false);
    let twin = pending(Scene::DrawScryThree, true);
    let (first, bindings) = graph_and_bindings(&engine);
    assert_eq!(first, graph_and_bindings(&twin).0);
    independent(&twin, &first);
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().visible_library.is_empty());
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    let native = HypotheticalPosition::new(engine, 1, bindings);
    let selected = vec![first.pending_object_group.as_ref().unwrap().candidates[0]];
    engine = *answer(&native, &first, selected).engine;
    let (graph, _) = graph_and_bindings(&engine);
    let view = projected_view(&engine, graph.viewer);
    independent(&engine, &graph);
    for mutation in 0..8 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.candidates.reverse(),
            1 => choice.prior.clear(),
            2 => choice.prior[0].decision_player = PlayerId(2),
            3 => {
                let duplicate = choice.prior[0].selected[0];
                choice.prior[0].selected.push(duplicate);
            }
            4 => choice.prior[0].candidates.reverse(),
            5 => choice.prior.push(choice.prior[0].clone()),
            6 => forged.visible_library[0].depth = 3,
            7 => forged
                .visible_library
                .push(crate::SemanticRevealedDrawCard {
                    handle: AnalysisHandle(9999),
                    definition: engine.card_pack().id_for_name("Forest").unwrap(),
                    owner: PlayerId(1),
                    depth: 3,
                    perpetual: Vec::new(),
                }),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([235; 16]),
                [236; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation} admitted"
        );
        assert!(
            crate::RecipientCheckpoint::new(
                view.recipient().knowledge().clone(),
                forged,
                view.recipient().rights().clone(),
            )
            .is_err(),
            "checkpoint forgery {mutation} admitted"
        );
    }
}

#[test]
fn ordered_library_choices_are_complete_search_actions() {
    let engine = pending(Scene::DrawScryThree, false);
    let (graph, bindings) = graph_and_bindings(&engine);
    let initial = HypotheticalPosition::new(engine, 1, bindings);
    let ordering = answer(&initial, &graph, Vec::new());
    let (graph, bindings) = graph_and_bindings(&ordering.engine);
    let native = HypotheticalPosition::new(*ordering.engine, 1, bindings);
    let rebuilt = independent(&native.engine, &graph);
    let choice = graph.pending_object_group.as_ref().unwrap();
    assert!(choice.ordered);
    assert_eq!(choice.candidates.len(), 3);
    let offered = rebuilt.legal_actions(64).expect("ordered library search");
    assert!(offered.complete);
    assert_eq!(offered.actions.len(), 6, "all three-card permutations");
    assert!(!rebuilt.legal_actions(2).unwrap().complete);
    for action in offered.actions {
        let crate::SimulationActionKind::SelectCards(ref selected) = action.kind else {
            panic!("unexpected library action: {action:?}");
        };
        let expected = answer(&native, &graph, selected.clone());
        let SimulationTransition::Complete { position, .. } =
            rebuilt.fork_after(&action, 4096).unwrap()
        else {
            panic!("ordered library action must complete");
        };
        assert_parity(&expected, &position);
    }
}
