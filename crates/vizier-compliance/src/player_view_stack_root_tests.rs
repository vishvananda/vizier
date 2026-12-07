//! Public stack procedures rebuild independent roots without redoing their prefix.
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::{ObjectRole, ZoneKind};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticReferenceGraph, SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn fixture(source: &str, count: usize, hold_counter: bool) -> MagicEngine {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "stack root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(count);
    if hold_counter {
        let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
            input.actions.last_mut().unwrap().kind.as_mut()
        else {
            panic!("counter cast");
        };
        cast.hold = true;
    }
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand, next: u64) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().unwrap_or(ClientCommandId(next)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let mut restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap_or_else(|error| panic!("checkpoint before {command:?}: {error:?}"));
    let outcome = engine.submit(meta, command.clone());
    assert_eq!(restored.submit(meta, command), outcome);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
        ),
        "{outcome:?}"
    );
}

fn pass(engine: &mut MagicEngine, next: u64) {
    let player = engine.project(PlayerId(1)).priority.holder.unwrap();
    submit(engine, player, MagicCommand::PassPriority, next);
}

fn stack(engine: &MagicEngine) -> Vec<vizier_core::ObjectId> {
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}

fn cascade(countered: bool) -> MagicEngine {
    let source = if countered {
        include_str!("testdata/cascade-countered-original.mtg")
    } else {
        include_str!("testdata/cascade-casts-lesser-original.mtg")
    };
    let mut engine = fixture(source, if countered { 3 } else { 2 }, countered);
    for next in 1000..1012 {
        if engine.pending_object_choice_decision().is_some() {
            return engine;
        }
        pass(&mut engine, next);
    }
    panic!("bounded Cascade prefix");
}

fn unearth() -> MagicEngine {
    let mut engine = fixture(
        include_str!("../../../compliance/cases/foundation/05-effects/unearth-end-step.mtg"),
        2,
        false,
    );
    for next in 1000..1008 {
        if stack(&engine).iter().any(|object| {
            matches!(
                engine.state().active_object(*object).unwrap().role,
                ObjectRole::StackAbility(_)
            )
        }) {
            return engine;
        }
        pass(&mut engine, next);
    }
    panic!("bounded Unearth schedule");
}

fn truth(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let flow = engine.state().active_flow_context().unwrap();
    let mut result = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let cards = |zone| {
            flow.objects_in(flow.location(zone, Some(player)).unwrap())
                .unwrap()
                .iter()
                .map(|object| {
                    engine
                        .state()
                        .active_object(*object)
                        .unwrap()
                        .representation
                        .card_like()
                        .unwrap()
                        .card_definition()
                        .unwrap()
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
    // A departed capture does not export its physical successor. These
    // fixtures assign that root-only hypothesis using distinct public cards.
    for snapshot in &graph.snapshots {
        match snapshot.incarnation {
            vizier_magic::SemanticIncarnation::Present(_) => {}
            vizier_magic::SemanticIncarnation::Departed(_) => {
                let matches = graph
                    .zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .chain(&graph.battlefield)
                    .filter(|row| {
                        row.owner == snapshot.owner
                            && row.representation.card_definition()
                                == snapshot.representation.card_definition()
                    })
                    .collect::<Vec<_>>();
                if let [successor] = matches.as_slice() {
                    result.successors.insert(snapshot.handle, successor.handle);
                } else if snapshot.owner == graph.viewer {
                    assert!(matches.is_empty(), "unique fixture successor");
                    let matches = graph
                        .recipient_hand
                        .iter()
                        .filter(|card| {
                            Some(card.definition) == snapshot.representation.card_definition()
                        })
                        .collect::<Vec<_>>();
                    let [successor] = matches.as_slice() else {
                        panic!("unique private fixture successor");
                    };
                    result.successors.insert(snapshot.handle, successor.handle);
                } else {
                    assert!(matches.is_empty(), "unique fixture successor");
                    let hand = result.hands.get(&snapshot.owner).unwrap();
                    let candidates = hand
                        .iter()
                        .enumerate()
                        .filter(|(_, definition)| {
                            Some(**definition) == snapshot.representation.card_definition()
                        })
                        .collect::<Vec<_>>();
                    let [(index, _)] = candidates.as_slice() else {
                        panic!("unique hidden fixture successor");
                    };
                    result.hidden_successors.insert(
                        snapshot.handle,
                        vizier_magic::SemanticHiddenCardSlot {
                            owner: snapshot.owner,
                            zone: ZoneKind::Hand,
                            index: u32::try_from(*index).unwrap(),
                        },
                    );
                }
            }
        }
    }
    result
}

fn rebuild(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    MagicEngine::from_semantic_graph(
        MatchId([241; 16]),
        [241; 32],
        engine.card_pack().clone(),
        graph,
        &truth(engine, graph),
    )
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let decoded =
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
            .unwrap();
    assert_eq!(decoded, graph);
    let rebuilt = rebuild(engine, &decoded)
        .unwrap_or_else(|error| panic!("fresh stack root for {viewer:?}: {error:?}"));
    assert_eq!(rebuilt.semantic_reference_graph(viewer).unwrap(), graph);
    rebuilt
}

fn finish(engine: &mut MagicEngine) {
    for next in 2000..2016 {
        if stack(engine).is_empty() {
            return;
        }
        assert!(engine.pending_object_choice_decision().is_none());
        pass(engine, next);
    }
    panic!("bounded stack completion");
}

fn answer_cascade(engine: &mut MagicEngine, cast: bool) {
    let choice = engine.pending_object_choice_decision().unwrap();
    let command = if cast {
        choice.choose(choice.candidates[0]).unwrap()
    } else {
        choice.cancel()
    };
    submit(engine, choice.player, command, 1500);
    finish(engine);
}

fn assert_future(native: &MagicEngine, rebuilt: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            rebuilt.semantic_reference_graph(viewer).unwrap(),
            native.semantic_reference_graph(viewer).unwrap(),
            "future recipient {viewer:?}"
        );
    }
}

fn player_view(engine: &MagicEngine, viewer: PlayerId) -> vizier_magic::PlayerView {
    use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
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
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    engine
        .player_view(
            &mut vizier_magic::ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(vizier_magic::SemanticLocation {
                    region: vizier_magic::SemanticRegionHandle(
                        u64::from(player.0) * 10 + kind as u64 + 1,
                    ),
                    container: None,
                })
            },
        )
        .expect("stack player view")
}

#[test]
fn cascade_waiting_view_rejects_forged_control_and_unpinned_public_selections() {
    crate::virtuous_role_foundation_tests::entry_target_and_resolution_rebuild_for_both_recipients(
    );
    let engine = cascade(false);
    let player = player_view(&engine, PlayerId(2));
    assert!(player.view().object_choice.is_none());
    assert!(player.decision_parent().is_none());
    assert!(player.view().bounded_choice_commands(16).is_err());
    let checkpoint = player.recipient();
    for mutation in 0..7 {
        let mut graph = checkpoint.graph().clone();
        match mutation {
            0 => graph.decision_control = None,
            1 => graph.decision_control.as_mut().unwrap().authority = PlayerId(2),
            2 => graph
                .pending_object_choice
                .as_mut()
                .unwrap()
                .candidates
                .clear(),
            3 => graph
                .stack
                .last_mut()
                .unwrap()
                .references
                .triggered
                .as_mut()
                .unwrap()
                .captures
                .clear(),
            4 => {
                let references = &mut graph.stack.last_mut().unwrap().references;
                references.ordered.push(references.ordered[0]);
            }
            5 => {
                // Public objects alone do not grant a foreign continuation.
                graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .definition = engine
                    .card_pack()
                    .catalog()
                    .abilities
                    .iter()
                    .find(|ability| ability.trigger.is_none())
                    .unwrap()
                    .id;
            }
            6 => {
                let choice = graph.pending_object_choice.as_mut().unwrap();
                choice.candidates.push(choice.candidates[0]);
            }
            _ => unreachable!("bounded mutation"),
        }
        let checkpoint = vizier_magic::RecipientCheckpoint::new(
            checkpoint.knowledge().clone(),
            graph,
            checkpoint.rights().clone(),
        );
        if mutation == 0 {
            assert!(checkpoint.is_err());
            continue;
        }
        if mutation == 6 && checkpoint.is_err() {
            continue;
        }
        let result = vizier_magic::PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            player.view().clone(),
            checkpoint.expect("structurally valid mutation"),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            None,
        );
        assert!(result.is_err(), "waiting admission mutation {mutation}");
    }
}

#[path = "player_view_discover_root_tests.rs"]
mod discover;

#[test]
fn cascade_public_choices_rebuild_for_both_recipients_and_resume_cast_or_decline() {
    discover::roots_resume_and_reject_forged_exile();
    for countered in [false, true] {
        let engine = cascade(countered);
        for viewer in [PlayerId(1), PlayerId(2)] {
            for cast in [false, true] {
                let mut rebuilt = root(&engine, viewer);
                let graph = rebuilt.semantic_reference_graph(viewer).unwrap();
                assert!(graph.pending_object_choice.is_some());
                assert_eq!(graph.decision_control.unwrap().authority, PlayerId(1));
                if viewer == PlayerId(2) {
                    assert!(rebuilt.project(viewer).object_choice.is_none());
                }
                let mut native = engine.clone();
                answer_cascade(&mut native, cast);
                answer_cascade(&mut rebuilt, cast);
                assert_future(&native, &rebuilt);
            }
        }
    }
}

#[test]
fn cascade_public_roots_reject_wrong_authority_and_malformed_exile_prefixes() {
    let engine = cascade(false);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut rebuilt = root(&engine, viewer);
        let choice = rebuilt.pending_object_choice_decision().unwrap();
        let meta = MagicCommandMeta {
            match_id: rebuilt.match_id(),
            command_id: rebuilt.pending_command_id().unwrap(),
            actor: ActorId(2),
            player: PlayerId(2),
            base_revision: rebuilt.state().revision(),
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            rebuilt.submit(meta, choice.choose(choice.candidates[0]).unwrap()),
            MagicOutcome::Rejected(_)
        ));
        for kind in 0..4 {
            let mut wrong = graph.clone();
            if kind == 0 {
                wrong
                    .pending_object_choice
                    .as_mut()
                    .unwrap()
                    .decision_player = PlayerId(2);
            }
            if kind == 1 {
                wrong
                    .pending_object_choice
                    .as_mut()
                    .unwrap()
                    .candidates
                    .clear();
            }
            if kind == 2 {
                let ability = wrong
                    .stack
                    .iter_mut()
                    .find(|row| row.references.triggered.is_some())
                    .unwrap();
                ability
                    .references
                    .ordered
                    .push(ability.references.ordered[0]);
            }
            if kind == 3 {
                wrong
                    .stack
                    .iter_mut()
                    .find(|row| row.references.triggered.is_some())
                    .unwrap()
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures
                    .clear();
            }
            assert!(
                rebuild(&engine, &wrong).is_err(),
                "mutation {kind}; recipient {viewer:?}"
            );
        }
    }
}

#[test]
fn unearth_empty_capture_trigger_rebuilds_for_both_recipients_and_exiles_its_source() {
    crate::virtuous_role_foundation_tests::damage_order_and_draws_rebuild_for_both_recipients();
    let engine = unearth();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut rebuilt = root(&engine, viewer);
        let graph = rebuilt.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph.stack[0]
                .references
                .triggered
                .as_ref()
                .unwrap()
                .captures
                .is_empty()
        );
        let mut native = engine.clone();
        finish(&mut native);
        finish(&mut rebuilt);
        assert_future(&native, &rebuilt);
        assert!(
            native
                .semantic_reference_graph(viewer)
                .unwrap()
                .battlefield
                .is_empty()
        );
    }
}

#[test]
fn unearth_trigger_roots_reject_invented_captures_and_missing_sources() {
    let engine = unearth();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut wrong = graph.clone();
        wrong.stack[0]
            .references
            .triggered
            .as_mut()
            .unwrap()
            .captures
            .push(vizier_magic::SemanticTriggerCapture::Player(PlayerId(1)));
        assert!(rebuild(&engine, &wrong).is_err());
        let mut missing = graph.clone();
        missing.battlefield.clear();
        assert!(rebuild(&engine, &missing).is_err());
    }
}
