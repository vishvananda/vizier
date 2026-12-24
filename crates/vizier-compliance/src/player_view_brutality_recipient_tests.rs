//! Printed multi-mode reveal/discard: chooser, replacement, and resumed roots.
use super::*;
use vizier_magic::state::ZoneKind;

const ORDINARY: &str = include_str!("testdata/brutality-recipient/printed-three-modes.mtg");
const REPLACEMENT: &str =
    include_str!("testdata/brutality-recipient/printed-three-modes-replacement.mtg");
const PRINTED: &str = include_str!("testdata/brutality-recipient/official.jsonl");

fn pending(replacement: bool) -> (MagicEngine, PlayerId, PlayerId, vizier_core::ObjectId) {
    let oracle = serde_json::from_str(PRINTED.trim()).unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Collective Brutality",
            "Riot Devils",
            "Lightning Bolt",
            "Divination",
            "Urza's Bauble",
            "Library of Leng",
        ],
        &[oracle],
    )
    .unwrap();
    let parsed = crate::parse_input(
        if replacement { REPLACEMENT } else { ORDINARY },
        "printed brutality root",
    )
    .unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let a = fixture.players["A"];
    let b = fixture.players["B"];
    let creature = fixture.objects["creature"];
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    let mut engine = executed.fixture.engine;
    crate::player_view_sequence_tests::pass(&mut engine);
    crate::player_view_sequence_tests::pass(&mut engine);
    (engine, a, b, creature)
}

fn rebuild_recipient(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    use vizier_core::{Hash256, MatchId};
    use vizier_magic::{SemanticLocation, SemanticRegionHandle, ViewerProjection};
    use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};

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
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("printed discard PlayerView");
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(view, decoded);
    let graph = decoded.recipient().graph();
    // This explicit offline hypothesis accounts for the actual two Bauble
    // incarnations. Their common definition cannot identify either successor.
    let mut hypothesis = engine
        .recipient_audit_successors(&projection, &decoded)
        .expect("offline audit successor witnesses");
    hypothesis.rights = engine
        .recipient_hidden_rights(viewer)
        .expect("fixture viewer rights");
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == viewer {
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
    vizier_magic::fault_capture::arm();
    let result = MagicEngine::from_semantic_graph(
        MatchId([247; 16]),
        [247; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    );
    if let Err(error) = &result {
        eprintln!(
            "printed discard root: {error:?}; {:?}",
            vizier_magic::fault_capture::notes()
        );
    }
    vizier_magic::fault_capture::disarm();
    result
}

fn definition(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
) -> vizier_content_magic::CardDefId {
    engine
        .state()
        .active_object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .card_definition()
        .unwrap()
}

fn zone_definitions(
    engine: &MagicEngine,
    player: PlayerId,
    zone: ZoneKind,
) -> Vec<vizier_content_magic::CardDefId> {
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(zone, Some(player)).unwrap())
        .unwrap()
        .iter()
        .map(|object| definition(engine, *object))
        .collect()
}

fn reject(engine: &mut MagicEngine, player: PlayerId, object: vizier_core::ObjectId) {
    let decision = engine.pending_object_group_decision().unwrap();
    let revision = engine.state().revision();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or_else(|| ClientCommandId(revision.0 + 500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(
        meta,
        MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: vec![object],
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Rejected(_)),
        "wrong chooser or ineligible object: {outcome:?}"
    );
    assert_eq!(engine.state().revision(), revision);
}

fn life(engine: &MagicEngine, player: PlayerId) -> i64 {
    engine
        .semantic_reference_graph(player)
        .unwrap()
        .players
        .iter()
        .find(|row| row.id == player)
        .unwrap()
        .life
        .get()
}

fn prove(replacement: bool, chosen_name: &str, remaining_name: &str) {
    let (mut engine, a, b, creature) = pending(replacement);
    let bolt = engine.card_pack().id_for_name("Lightning Bolt").unwrap();
    let sorcery = engine.card_pack().id_for_name("Divination").unwrap();
    let bauble = engine.card_pack().id_for_name("Urza's Bauble").unwrap();
    let wanted = engine.card_pack().id_for_name(chosen_name).unwrap();
    let remaining = engine.card_pack().id_for_name(remaining_name).unwrap();
    // The revealed hand is a card set, so the choice is a group of exactly one.
    let decision = engine
        .pending_object_group_decision()
        .expect("printed revealed hand choice");
    assert_eq!(decision.player, a);
    assert_eq!((decision.minimum, decision.maximum), (1, 1));
    let candidates: Vec<_> = decision
        .candidates
        .iter()
        .map(|id| definition(&engine, *id))
        .collect();
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates.contains(&bolt)
            && candidates.contains(&sorcery)
            && !candidates.contains(&bauble)
    );
    let valid = *decision
        .candidates
        .iter()
        .find(|id| definition(&engine, **id) == wanted)
        .unwrap();
    let flow = engine.state().active_flow_context().unwrap();
    let hand = flow
        .objects_in(flow.location(ZoneKind::Hand, Some(b)).unwrap())
        .unwrap();
    let ineligible = *hand
        .iter()
        .find(|id| definition(&engine, **id) == bauble)
        .unwrap();
    reject(&mut engine, b, valid);
    reject(&mut engine, a, ineligible);

    assert_eq!(
        (life(&engine, a), life(&engine, b)),
        (20, 20),
        "later mode has not resolved"
    );
    let current = engine.current_characteristics(creature).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (2, 3)
    );
    assert_eq!(
        zone_definitions(&engine, a, ZoneKind::Graveyard)
            .iter()
            .filter(|id| **id == bauble)
            .count(),
        2,
        "both printed discard costs have already been paid"
    );
    let graph_a = engine.semantic_reference_graph(a).unwrap();
    let graph_b = engine.semantic_reference_graph(b).unwrap();
    let shown: Vec<_> = graph_a
        .visible_other_hands
        .iter()
        .filter(|card| card.owner == b)
        .map(|card| card.definition)
        .collect();
    assert_eq!(
        shown.len(),
        3,
        "reveal is public, including the ineligible artifact"
    );
    assert!(shown.contains(&bolt) && shown.contains(&sorcery) && shown.contains(&bauble));
    assert_eq!(graph_b.recipient_hand.len(), 3);
    assert!(graph_a.pending_object_group.is_some());
    assert!(
        graph_b.pending_object_group.is_none(),
        "the nonchooser does not receive an actionable decision"
    );
    match rebuild_recipient(&engine, b) {
        Ok(root) => assert!(root.pending_object_group_decision().is_none()),
        Err(vizier_magic::SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("unexpected nonchooser reconstruction failure: {error:?}"),
    }
    let mut root = rebuild_recipient(&engine, a).expect("chooser independent root");
    let mut native = crate::player_view_sequence_tests::checkpoint(&engine);
    for position in [&mut native, &mut root] {
        let choice = position.pending_object_group_decision().unwrap();
        let selected = *choice
            .candidates
            .iter()
            .find(|id| definition(position, **id) == wanted)
            .unwrap();
        crate::player_view_sequence_tests::submit(
            position,
            a,
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: vec![selected],
            },
        );
    }
    if replacement {
        for position in [&mut native, &mut root] {
            let placement = position
                .pending_discard_placement_decision()
                .expect("Library of Leng replacement");
            assert_eq!(placement.player, b);
            assert_eq!(placement.cards.len(), 1);
            assert_eq!(definition(position, placement.cards[0]), wanted);
        }
        // The revealed-hand chooser cannot make the discard owner's separate
        // Library of Leng replacement choice, even with the exact offered card.
        let choice = native.pending_discard_placement_decision().unwrap();
        let revision = native.state().revision();
        let meta = MagicCommandMeta {
            match_id: native.match_id(),
            command_id: native
                .pending_command_id()
                .unwrap_or_else(|| ClientCommandId(revision.0 + 500)),
            actor: ActorId(u64::from(a.0)),
            player: a,
            base_revision: revision,
            origin: CommandOrigin::Player,
        };
        let denied = native.submit(
            meta,
            MagicCommand::ChooseDiscardPlacement {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                library_top: choice.cards.clone(),
            },
        );
        assert!(
            matches!(denied, MagicOutcome::Rejected(_)),
            "wrong replacement chooser: {denied:?}"
        );
        assert_eq!(native.state().revision(), revision);
        // Even the owner cannot put one discarded card on top twice.
        // Refusal must keep the pending choice usable after reconstruction.
        let duplicate = native.submit(
            MagicCommandMeta {
                actor: ActorId(u64::from(b.0)),
                player: b,
                ..meta
            },
            MagicCommand::ChooseDiscardPlacement {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                library_top: vec![choice.cards[0]; 2],
            },
        );
        assert!(
            matches!(duplicate, MagicOutcome::Rejected(_)),
            "{duplicate:?}"
        );
        assert_eq!(native.state().revision(), revision);
        assert_eq!(native.pending_discard_placement_decision(), Some(choice));
        let mut placement_root =
            rebuild_recipient(&native, b).expect("discard owner's replacement root");
        for position in [&mut native, &mut root, &mut placement_root] {
            let choice = position.pending_discard_placement_decision().unwrap();
            crate::player_view_sequence_tests::submit(
                position,
                b,
                MagicCommand::ChooseDiscardPlacement {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    library_top: choice.cards.clone(),
                },
            );
        }
        for viewer in [a, b] {
            assert_eq!(
                placement_root.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
        assert_eq!(
            zone_definitions(&native, b, ZoneKind::Library).last(),
            Some(&wanted)
        );
        assert!(!zone_definitions(&native, b, ZoneKind::Graveyard).contains(&wanted));
    } else {
        assert!(zone_definitions(&native, b, ZoneKind::Graveyard).contains(&wanted));
    }
    assert!(zone_definitions(&native, b, ZoneKind::Hand).contains(&remaining));
    assert!(zone_definitions(&native, b, ZoneKind::Hand).contains(&bauble));
    assert_eq!(
        (life(&native, a), life(&native, b)),
        (22, 18),
        "later life mode resolves exactly once"
    );
    let current = native.current_characteristics(creature).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        (0, 1),
        "creature mode resolves exactly once"
    );
    for viewer in [a, b] {
        assert_eq!(
            root.semantic_reference_graph(viewer).unwrap(),
            native.semantic_reference_graph(viewer).unwrap()
        );
    }
}

#[test]
fn printed_brutality_revealed_choice_roots_and_modes_resume_once() {
    prove(false, "Lightning Bolt", "Divination");
    prove(false, "Divination", "Lightning Bolt");
}

#[test]
fn printed_brutality_replacement_choice_rebuilds_and_resumes_modes() {
    prove(true, "Lightning Bolt", "Divination");
}
