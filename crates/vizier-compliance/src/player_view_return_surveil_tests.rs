//! Canonical return and surveil prefixes must reconstruct current recipient decisions.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use std::collections::BTreeMap;
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    AnalysisHandle, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PlayerView, SemanticHiddenCardSlot, SemanticIncarnation, SemanticLocation,
    SemanticReferenceGraph, SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const SOURCE: &str = include_str!("testdata/return-nonland-then-surveil-probe.mtg");

fn pending(source: &str) -> MagicEngine {
    pending_with_cards(source, &["Plains", "Island", "Swamp", "Mountain", "Forest"])
}

fn pending_with_cards(source: &str, cards: &[&str]) -> MagicEngine {
    let compiler = CasePackCompiler::for_named_cards(cards).expect("small canonical compiler");
    let parsed = parse_input(source, "return and surveil root").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("overlay");
    let mut input = elaborate_input(parsed, &pack).expect("elaborate");
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("canonical cast");
    };
    cast.hold = true;
    let fixture = build_fixture(&input, pack).expect("fixture");
    let executed = execute_fixture(fixture, &input).expect("execute");
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    let mut engine = executed.fixture.engine;
    for next in 100..108 {
        if engine.pending_object_group_decision().is_some() {
            return engine;
        }
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority");
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(next),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("return then surveil did not suspend");
}

fn presented(engine: &MagicEngine, viewer: PlayerId) -> (PlayerView, ViewerProjection) {
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("return and surveil player view");
    let graph = view.recipient().graph();
    assert_eq!(
        decode_reference_graph(
            &encode_reference_graph(graph).expect("encode"),
            engine.card_pack()
        )
        .expect("decode"),
        *graph
    );
    (view, projection)
}

fn objects(engine: &MagicEngine, kind: ZoneKind, player: PlayerId) -> Vec<vizier_core::ObjectId> {
    let flow = engine.state().active_flow_context().expect("active flow");
    flow.objects_in(flow.location(kind, Some(player)).expect("zone"))
        .expect("zone objects")
        .to_vec()
}

fn truth(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut result = SemanticRootHypothesis {
        rights: engine
            .recipient_hidden_rights(graph.viewer)
            .expect("rights"),
        ..Default::default()
    };
    for player in engine.players() {
        let cards = |kind| {
            objects(engine, kind, player)
                .iter()
                .map(|object| {
                    engine
                        .state()
                        .active_object(*object)
                        .expect("card object")
                        .representation
                        .card_like()
                        .expect("card like")
                        .card_definition()
                        .expect("card")
                })
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        result.libraries.insert(player, library);
        result.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                cards(ZoneKind::Hand)
            },
        );
    }
    for snapshot in &graph.snapshots {
        if !matches!(snapshot.incarnation, SemanticIncarnation::Departed(_))
            || snapshot.representation.is_token()
        {
            continue;
        }
        let definition = snapshot
            .representation
            .card_definition()
            .expect("public returned definition");
        if snapshot.owner == graph.viewer {
            let card = graph
                .recipient_hand
                .iter()
                .find(|card| card.definition == definition)
                .expect("own returned card");
            result.successors.insert(snapshot.handle, card.handle);
        } else {
            let index = result.hands[&snapshot.owner]
                .iter()
                .position(|card| *card == definition)
                .expect("truth's returned hidden card");
            result.hidden_successors.insert(
                snapshot.handle,
                SemanticHiddenCardSlot {
                    owner: snapshot.owner,
                    zone: ZoneKind::Hand,
                    index: u32::try_from(index).unwrap(),
                },
            );
        }
    }
    result
}

fn root(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> (MagicEngine, BTreeMap<AnalysisHandle, vizier_core::ObjectId>) {
    let rebuilt = MagicEngine::from_semantic_graph(
        MatchId([221; 16]),
        [222; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
    .expect("independent return and surveil root");
    let handles = graph
        .pending_object_choice
        .as_ref()
        .map(|choice| choice.candidates.clone())
        .or_else(|| {
            graph
                .pending_object_group
                .as_ref()
                .map(|choice| choice.candidates.clone())
        })
        .expect("current recipient candidates");
    let candidates = rebuilt
        .pending_object_choice_decision()
        .map(|choice| choice.candidates)
        .or_else(|| {
            rebuilt
                .pending_object_group_decision()
                .map(|choice| choice.candidates)
        })
        .expect("rebuilt candidates");
    assert_eq!(handles.len(), candidates.len());
    (rebuilt, handles.into_iter().zip(candidates).collect())
}

fn resume(engine: &mut MagicEngine, objects: Vec<vizier_core::ObjectId>) {
    let (player, command) = if let Some(choice) = engine.pending_object_choice_decision() {
        (
            choice.player,
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: objects[0],
            },
        )
    } else {
        let choice = engine
            .pending_object_group_decision()
            .expect("subset decision");
        (
            choice.player,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects,
            },
        )
    };
    let mut checkpoint = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("restore pending return and surveil checkpoint");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().expect("pending command"),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command.clone());
    assert_eq!(checkpoint.submit(meta, command), outcome);
    assert_eq!(
        checkpoint.serialization_record(),
        engine.serialization_record()
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "{outcome:?}"
    );
}

fn assert_counts_same(native: &MagicEngine, rebuilt: &MagicEngine) {
    for player in native.players() {
        for zone in [ZoneKind::Hand, ZoneKind::Library, ZoneKind::Graveyard] {
            assert_eq!(
                objects(native, zone, player).len(),
                objects(rebuilt, zone, player).len(),
                "{player:?} {zone:?}"
            );
        }
    }
}

#[test]
fn returned_permanent_surveil_roots_resume_all_subsets_and_order_without_returning_again() {
    // This private variant exercises all two-card subset and ordering prefixes;
    // the printed public replacement surveils only one card.
    let source = include_str!("testdata/return-nonland-then-surveil-original.mtg")
        .replace("Surveil 1.", "Surveil 2.");
    let engine = pending(&source);
    assert_eq!(objects(&engine, ZoneKind::Hand, PlayerId(2)).len(), 1);
    let (view, projection) = presented(&engine, PlayerId(1));
    let graph = view.recipient().graph();
    let choice = graph.pending_object_group.as_ref().expect("surveil");
    assert_eq!(choice.candidates.len(), 2);
    assert_eq!(graph.visible_library.len(), 2);
    for mask in 0u32..4 {
        let selected = choice
            .candidates
            .iter()
            .enumerate()
            .filter_map(|(i, handle)| (mask & (1 << i) != 0).then_some(*handle))
            .collect::<Vec<_>>();
        let mut native = engine.clone();
        let (mut rebuilt, bindings) = root(&engine, graph);
        let native_objects = selected
            .iter()
            .map(|handle| projection.resolve(handle.0).unwrap())
            .collect();
        let rebuilt_objects = selected.iter().map(|handle| bindings[handle]).collect();
        resume(&mut native, native_objects);
        resume(&mut rebuilt, rebuilt_objects);
        assert_counts_same(&native, &rebuilt);
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                native.semantic_reference_graph(viewer).unwrap(),
                rebuilt.semantic_reference_graph(viewer).unwrap()
            );
        }
        if let Some(order) = native.pending_object_group_decision() {
            assert_eq!(mask, 0);
            let (view, projection) = presented(&native, PlayerId(1));
            let graph = view.recipient().graph();
            assert_eq!(graph.pending_object_group.as_ref().unwrap().prior.len(), 1);
            let selected = graph
                .pending_object_group
                .as_ref()
                .unwrap()
                .candidates
                .iter()
                .rev()
                .copied()
                .collect::<Vec<_>>();
            let (mut second_root, bindings) = root(&native, graph);
            resume(
                &mut native,
                selected
                    .iter()
                    .map(|handle| projection.resolve(handle.0).unwrap())
                    .collect(),
            );
            resume(
                &mut second_root,
                selected.iter().map(|handle| bindings[handle]).collect(),
            );
            assert_eq!(order.minimum, 2);
            assert_counts_same(&native, &second_root);
            for viewer in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    native.semantic_reference_graph(viewer).unwrap(),
                    second_root.semantic_reference_graph(viewer).unwrap()
                );
            }
        }
        assert_eq!(objects(&native, ZoneKind::Hand, PlayerId(2)).len(), 1);
        assert_eq!(
            objects(&native, ZoneKind::Graveyard, PlayerId(1)).len(),
            1 + mask.count_ones() as usize
        );
    }
}

#[test]
fn returned_permanent_surveil_views_hide_twins_and_reject_changed_window_and_owner() {
    let source = SOURCE.replace(
        "  mana A",
        "  zone B.hand unordered { card \"Plains\" as $hidden; }\n  mana A",
    );
    let twin = source.replace("card \"Plains\" as $hidden", "card \"Mountain\" as $hidden");
    let engine = pending(&source);
    let other = pending(&twin);
    let (view, _) = presented(&engine, PlayerId(1));
    let graph = view.recipient().graph();
    assert_eq!(
        *graph,
        *presented(&other, PlayerId(1)).0.recipient().graph()
    );
    let (opponent, _) = presented(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert!(opponent.recipient().graph().visible_library.is_empty());
    for mutation in 0..5 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.decision_player = PlayerId(2),
            1 => choice.maximum = 2,
            2 => choice.candidates.push(choice.candidates[0]),
            3 => choice.ordered = false,
            4 => invalid.snapshots.clear(),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([231; 16]),
                [232; 32],
                engine.card_pack().clone(),
                &invalid,
                &truth(&engine, &invalid)
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn damage_then_scry_one_rebuilds_its_inspection_without_repeating_damage() {
    let source = include_str!("testdata/jaya-s-firenado-probe.mtg");
    let engine = pending_with_cards(
        source,
        &[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Jaya's Firenado",
        ],
    );
    let viewer = PlayerId(1);
    let (view, projection) = presented(&engine, viewer);
    let graph = view.recipient().graph().clone();
    let choice = graph.pending_object_group.as_ref().expect("scry one");
    assert_eq!(
        (choice.minimum, choice.maximum, choice.ordered),
        (0, 1, true)
    );
    assert_eq!(choice.candidates.len(), 1);
    assert_eq!(graph.visible_library.len(), 1);
    for selected in [Vec::new(), choice.candidates.clone()] {
        let mut native = engine.clone();
        let (mut rebuilt, bindings) = root(&engine, &graph);
        assert_counts_same(&native, &rebuilt);
        let rebuilt_graph = rebuilt
            .semantic_reference_graph(viewer)
            .expect("root graph");
        assert_eq!(
            rebuilt_graph.battlefield[0].counters,
            graph.battlefield[0].counters
        );
        assert!(
            graph.battlefield[0]
                .counters
                .values()
                .any(|value| value.get() == 3)
        );
        resume(
            &mut native,
            selected
                .iter()
                .map(|handle| projection.resolve(handle.0).unwrap())
                .collect(),
        );
        resume(
            &mut rebuilt,
            selected.iter().map(|handle| bindings[handle]).collect(),
        );
        assert_counts_same(&native, &rebuilt);
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                native.semantic_reference_graph(viewer).unwrap(),
                rebuilt.semantic_reference_graph(viewer).unwrap()
            );
        }
        assert!(native.pending_object_group_decision().is_none());
    }
}

#[test]
fn damage_then_scry_hides_uninspected_order_and_rejects_forged_windows() {
    let source = include_str!("testdata/jaya-s-firenado-probe.mtg").replace(
        "card @filler as $bottom;",
        "card \"Plains\" as $bottom;\n    card \"Mountain\" as $middle;",
    );
    let twin = source.replace(
        "card \"Plains\" as $bottom;\n    card \"Mountain\" as $middle;",
        "card \"Mountain\" as $bottom;\n    card \"Plains\" as $middle;",
    );
    let cards = &[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Jaya's Firenado",
    ];
    let engine = pending_with_cards(&source, cards);
    let other = pending_with_cards(&twin, cards);
    let (view, _) = presented(&engine, PlayerId(1));
    let graph = view.recipient().graph();
    assert_eq!(
        *graph,
        *presented(&other, PlayerId(1)).0.recipient().graph()
    );
    let (opponent, _) = presented(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert!(opponent.recipient().graph().visible_library.is_empty());
    for mutation in 0..6 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_object_group.as_mut().unwrap();
        match mutation {
            0 => choice.decision_player = PlayerId(2),
            1 => choice.maximum = 2,
            2 => choice.candidates.push(choice.candidates[0]),
            3 => choice.ordered = false,
            4 => choice.source = None,
            5 => invalid.visible_library[0].depth = 1,
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([233; 16]),
                [234; 32],
                engine.card_pack().clone(),
                &invalid,
                &truth(&engine, &invalid)
            )
            .is_err(),
            "accepted forged scry window {mutation}"
        );
    }
}

#[test]
fn canonical_damage_then_scry_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/DMU/jaya-s-firenado", 0)]);
}
