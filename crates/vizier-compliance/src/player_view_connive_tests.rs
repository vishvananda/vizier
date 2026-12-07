//! Canonical connive prefixes must reconstruct current recipient decisions.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use std::collections::BTreeMap;
use vizier_core::{ActorId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    AnalysisHandle, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PlayerView, SemanticLocation, SemanticObjectChoiceOrigin, SemanticReferenceGraph,
    SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const SINGLE: &str = include_str!("testdata/connive-root-single.mtg");
const SEQUENCE: &str = include_str!("testdata/connive-root-sequence.mtg");

fn prefix(source: &str, actions: usize) -> MagicEngine {
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .expect("small canonical compiler");
    let parsed = parse_input(source, "connive root prefix").expect("parse canonical source");
    let pack = compiler.compile_fixture(&parsed).expect("compile overlay");
    let mut input = elaborate_input(parsed, &pack).expect("elaborate canonical source");
    input.actions.truncate(1);
    let fixture = build_fixture(&input, pack).expect("build prefix");
    let executed = execute_fixture(fixture, &input).expect("execute prefix");
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    let mut engine = executed.fixture.engine;
    for _ in 1..actions {
        let choice = engine
            .pending_object_choice_decision()
            .expect("next canonical discard");
        assert!(!choice.candidates.is_empty());
        resume(&mut engine, vec![choice.candidates[0]]);
    }
    engine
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
        .expect("connive player view");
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
    .expect("independent connive root");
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
    .expect("restore pending connive checkpoint");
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

fn assert_phased_root(engine: &MagicEngine, viewer: PlayerId) {
    use vizier_magic::state::{Duration, RuleTag};
    use vizier_magic::{SemanticCostSource, SemanticStoredValue};
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("phased future graph");
    let hypothesis = truth(engine, &graph);
    let rebuilt = MagicEngine::from_semantic_graph(
        MatchId([223; 16]),
        [224; 32],
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
    )
    .expect("independent already phased root");
    assert_counts_same(engine, &rebuilt);
    assert_eq!(
        rebuilt
            .semantic_reference_graph(viewer)
            .expect("phased root graph"),
        graph
    );
    for mutation in 0..3 {
        let mut invalid = graph.clone();
        let marker = invalid
            .battlefield
            .iter_mut()
            .flat_map(|row| &mut row.designations)
            .find(|marker| marker.kind.0 == 11)
            .expect("next turn phase-in marker");
        match mutation {
            0 => marker.slot = 1,
            1 => marker.source = SemanticCostSource::Rule(RuleTag(0)),
            2 => marker.value = SemanticStoredValue::Bool(false),
            _ => unreachable!(),
        }
        assert_eq!(marker.duration, Duration::Permanent);
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([223; 16]),
                [224; 32],
                engine.card_pack().clone(),
                &invalid,
                &hypothesis
            )
            .is_err(),
            "phase-in marker mutation {mutation}"
        );
    }
}

#[test]
fn connive_roots_resume_each_occurrence_and_every_subset_without_redrawing() {
    let source = SEQUENCE.replace("state {", "state {\n  card \"Maze of Ith\" as $extra_land { owner = A; controller = A; zone = hand; }\n  card \"Urza's Bauble\" as $extra_nonland { owner = A; controller = A; zone = hand; }");
    for actions in 1..=3 {
        let engine = prefix(&source, actions);
        let (view, projection) = presented(&engine, PlayerId(1));
        let graph = view.recipient().graph();
        let (rebuilt, bindings) = root(&engine, graph);
        assert_counts_same(&engine, &rebuilt);
        if actions <= 2 {
            assert_eq!(
                graph.pending_object_choice.as_ref().unwrap().origin,
                SemanticObjectChoiceOrigin::EvaluatedConnive {
                    occurrence: u32::try_from(actions - 1).expect("occurrence")
                }
            );
        }
        let candidates = graph
            .pending_object_choice
            .as_ref()
            .map(|choice| &choice.candidates)
            .or_else(|| {
                graph
                    .pending_object_group
                    .as_ref()
                    .map(|choice| &choice.candidates)
            })
            .unwrap();
        let selections = if actions <= 2 {
            candidates
                .iter()
                .map(|candidate| vec![*candidate])
                .collect::<Vec<_>>()
        } else {
            (0..(1 << candidates.len()))
                .map(|mask| {
                    candidates
                        .iter()
                        .enumerate()
                        .filter_map(|(index, handle)| {
                            ((mask & (1 << index)) != 0).then_some(*handle)
                        })
                        .collect()
                })
                .collect()
        };
        for selection in selections {
            let mut native = engine.clone();
            let mut independent = rebuilt.clone();
            resume(
                &mut native,
                selection
                    .iter()
                    .map(|handle| projection.resolve(handle.0).unwrap())
                    .collect(),
            );
            resume(
                &mut independent,
                selection.iter().map(|handle| bindings[handle]).collect(),
            );
            assert_counts_same(&native, &independent);
            for player in native.players() {
                if actions == 3 && !selection.is_empty() {
                    assert_phased_root(&native, player);
                }
                assert_eq!(
                    native
                        .semantic_reference_graph(player)
                        .expect("native future"),
                    independent
                        .semantic_reference_graph(player)
                        .expect("root future")
                );
            }
        }
    }
}

#[test]
fn connive_chooser_views_hide_twins_and_reject_invalid_progress() {
    let source = SEQUENCE.replace(
        "state {",
        "state {\n  card \"Maze of Ith\" as $hidden { owner = B; controller = B; zone = hand; }",
    );
    let twin = source.replace(
        "card \"Maze of Ith\" as $hidden",
        "card \"Urza's Bauble\" as $hidden",
    );
    let engine = prefix(&source, 1);
    let (view, _) = presented(&engine, PlayerId(1));
    let graph = view.recipient().graph();
    assert_eq!(
        presented(&prefix(&twin, 1), PlayerId(1))
            .0
            .recipient()
            .graph(),
        graph
    );
    let other = presented(&engine, PlayerId(2)).0;
    assert!(other.recipient().graph().pending_object_choice.is_none());
    assert!(other.view().object_choice.is_none());
    for mutation in 0..4 {
        let mut invalid = graph.clone();
        let choice = invalid.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => choice.origin = SemanticObjectChoiceOrigin::EvaluatedConnive { occurrence: 10 },
            1 => choice.candidates[0] = invalid.battlefield[0].handle,
            2 => choice.decision_player = PlayerId(2),
            3 => choice.chosen = vec![choice.candidates[0], choice.candidates[0]],
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([221; 16]),
                [222; 32],
                engine.card_pack().clone(),
                &invalid,
                &truth(&engine, graph)
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
}

#[test]
fn connive_roots_bind_each_target_controller_as_the_discard_chooser() {
    for chooser in [PlayerId(1), PlayerId(2)] {
        let source = if chooser == PlayerId(1) {
            SINGLE.to_owned()
        } else {
            SINGLE
                .replace(
                    "owner = A; controller = A; zone = battlefield",
                    "owner = B; controller = B; zone = battlefield",
                )
                .replace("zone A.library", "zone B.library")
        };
        let engine = prefix(&source, 1);
        let (view, _) = presented(&engine, chooser);
        let graph = view.recipient().graph();
        assert_eq!(
            graph
                .pending_object_choice
                .as_ref()
                .unwrap()
                .decision_player,
            chooser
        );
        let (rebuilt, _) = root(&engine, graph);
        assert_counts_same(&engine, &rebuilt);
        let hidden = presented(&engine, PlayerId(3 - chooser.0)).0;
        assert!(hidden.recipient().graph().pending_object_choice.is_none());
    }
}

#[test]
fn opposing_creature_connives_without_a_counter_when_its_controller_discards_land() {
    use crate::ExecutionPath;

    let source = include_bytes!("testdata/connive-opposing-land-discard.mtg");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, "opposing land discard", ExecutionPath::Native);
    let recipient = run(source, "opposing land discard", ExecutionPath::PlayerView);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);

    let facts = String::from_utf8(native.output).unwrap();
    for expected in [
        "$drawn.zone = B.graveyard;",
        "$creature.power = 2;",
        "$creature.toughness = 2;",
        "stack.objects = [];",
    ] {
        assert!(facts.lines().any(|line| line == expected), "{facts}");
    }
}
