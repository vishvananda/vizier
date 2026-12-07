//! Aftermath exercises the same fixtures at native and recipient boundaries.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::{ModeId, ZoneKind};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PaymentSelection, SemanticLocation, SemanticRegionHandle, ViewerProjection,
};
use vizier_magic_wire::{decode_player_view, encode_player_view};

pub(super) fn aftermath_cases_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/aftermath-instant", 0),
        ("foundation/02-casting/aftermath-sorcery", 0),
        ("foundation/02-casting/aftermath-front-hand", 0),
        ("foundation/02-casting/aftermath-countered", 0),
        ("foundation/02-casting/aftermath-returned", 0),
        ("foundation/02-casting/aftermath-fizzled", 0),
        ("sets/AKH/spring-mind", 0),
    ]);
    departing_artifact_target_fizzle_agrees_through_both_recipients();
}

#[test]
fn departing_artifact_target_fizzle_agrees_through_both_recipients() {
    let source = include_bytes!("testdata/aftermath-target-departure.mtg");
    let expected = include_str!("testdata/aftermath-target-departure.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "aftermath-target-departure.mtg",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "aftermath-target-departure.mtg",
        crate::ExecutionPath::PlayerView,
    );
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
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(super) fn aftermath_near_misses_are_rules_rejections_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/aftermath-hand-near-miss", 1),
        (
            "foundation/02-casting/aftermath-front-graveyard-near-miss",
            1,
        ),
        (
            "foundation/02-casting/aftermath-without-keyword-near-miss",
            1,
        ),
        (
            "foundation/02-casting/aftermath-sorcery-timing-near-miss",
            1,
        ),
    ]);
}

fn fixture() -> (MagicEngine, vizier_core::ObjectId) {
    let source =
        include_str!("testdata/aftermath-instant-root.mtg").replace("blue: 1, green: 1", "blue: 1");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Generic Beginning // Generic Instant Aftermath",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(&source, "aftermath root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let built = crate::build_fixture(&input, pack).unwrap();
    input.actions.clear();
    let executed = crate::execute_fixture(built, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    (executed.fixture.engine, executed.fixture.objects["subject"])
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or(ClientCommandId(engine.state().revision().0 + 500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command);
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
        ),
        "{outcome:?}"
    );
    outcome
}

fn advance(engine: &mut MagicEngine) {
    if let Some(pending) = engine.pending_mode_decision() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes: vec![ModeId(2)],
            },
        );
    } else if let Some(pending) = engine.pending_payment() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    floating: vec![0],
                    ..Default::default()
                }),
            },
        );
    } else {
        crate::player_view_sequence_tests::pass(engine);
    }
}

fn round_trip_view(engine: &MagicEngine, viewer: PlayerId) {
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
    .unwrap();
    let view = engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap();
    assert_eq!(
        decode_player_view(&encode_player_view(&view).unwrap(), engine.card_pack()).unwrap(),
        view
    );
}

fn rebuild(
    engine: &MagicEngine,
    graph: &vizier_magic::SemanticReferenceGraph,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    let mut hypothesis = vizier_magic::SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                hand
            },
        );
    }
    for snapshot in &graph.snapshots {
        if !matches!(
            snapshot.incarnation,
            vizier_magic::SemanticIncarnation::Departed(_)
        ) {
            continue;
        }
        let candidates = graph
            .zones
            .iter()
            .filter(|zone| {
                graph.locations.regions.iter().any(|region| {
                    region.handle == zone.location.region
                        && matches!(
                            region.configuration.kind,
                            ZoneKind::Graveyard | ZoneKind::Exile
                        )
                })
            })
            .flat_map(|zone| &zone.cards)
            .filter(|row| {
                row.owner == snapshot.owner
                    && row.representation.card_definition()
                        == snapshot.representation.card_definition()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            candidates.len(),
            1,
            "unique public successor in this fixture"
        );
        hypothesis
            .successors
            .insert(snapshot.handle, candidates[0].handle);
    }
    let decoded = vizier_magic_wire::decode_reference_graph(
        &vizier_magic_wire::encode_reference_graph(graph).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(&decoded, graph);
    MagicEngine::from_semantic_graph(
        MatchId([127; 16]),
        [127; 32],
        engine.card_pack().clone(),
        &decoded,
        &hypothesis,
    )
}

pub(super) fn graveyard_face_and_payment_rebuild_from_both_recipients() {
    let (mut engine, object) = fixture();
    for boundary in 0..6 {
        for viewer in engine.players() {
            round_trip_view(&engine, viewer);
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = rebuild(&engine, &graph);
            if [1, 2].contains(&boundary) && viewer != PlayerId(1) {
                assert!(matches!(
                    rebuilt,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ));
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary > 0 && boundary < 5 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary == 0 {
            assert!(matches!(
                submit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object }),
                MagicOutcome::SuspendedModes(_)
            ));
        } else if boundary < 5 {
            advance(&mut engine);
        }
    }
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    assert!(graph.stack.is_empty());
    assert_eq!(
        graph
            .players
            .iter()
            .find(|player| player.id == PlayerId(1))
            .unwrap()
            .life
            .get(),
        23
    );
    assert!(graph.zones.iter().any(|zone| {
        graph.locations.regions.iter().any(|region| {
            region.handle == zone.location.region && region.configuration.kind == ZoneKind::Exile
        }) && zone.cards.len() == 1
    }));
}
