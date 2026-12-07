//! Face-down facts and public timing survive independent recipient roots.
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    AbilityActivation, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticReferenceGraph, SemanticRootHypothesis, SemanticRowRepresentation,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn fixture(source: &str, count: usize) -> MagicEngine {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Lightning Bolt",
        "Hide in Plain Sight",
        "Maze of Ith",
        "Cloud Dragon",
        "Reach Through Mists",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "face-down root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(count);
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

fn truth(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut result = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    let flow = engine.state().active_flow_context().unwrap();
    for player in engine.players() {
        let cards = |kind| {
            flow.objects_in(flow.location(kind, Some(player)).unwrap())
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
    // This fixture has at most one newly drawn card in another player's hand.
    // Its physical link is an explicit root hypothesis, never a disclosed fact.
    for fact in &graph.rules_history {
        if let vizier_magic::state::HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = fact.kind
            && player != graph.viewer
            && result
                .hands
                .get(&player)
                .is_some_and(|hand| hand.len() == 1)
        {
            result
                .drawn_hand_slots
                .entry(player)
                .or_default()
                .insert(ordinal, 0);
        }
    }
    for row in graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
    {
        match &row.representation {
            SemanticRowRepresentation::Known(_) => {}
            SemanticRowRepresentation::OpaqueFaceDown(_) => {
                let objects = [ZoneKind::Battlefield, ZoneKind::Exile]
                    .into_iter()
                    .flat_map(|kind| {
                        flow.objects_in(flow.location(kind, None).unwrap())
                            .unwrap()
                            .iter()
                            .copied()
                    })
                    .filter(|object| {
                        engine
                            .state()
                            .active_object(*object)
                            .unwrap()
                            .representation
                            .card_like()
                            .is_some_and(|card| card.face.face_down.is_some())
                    })
                    .collect::<Vec<_>>();
                assert!(!objects.is_empty());
                let definitions = objects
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
                    .collect::<std::collections::BTreeSet<_>>();
                assert_eq!(
                    definitions.len(),
                    1,
                    "explicit exchangeable opaque assignments"
                );
                let object = objects[0];
                let definition = engine
                    .state()
                    .active_object(object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap()
                    .card_definition()
                    .unwrap();
                result.opaque_cards.insert(row.handle, definition);
            }
        }
    }
    result
}

fn rebuild(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    MagicEngine::from_semantic_graph(
        MatchId([242; 16]),
        [242; 32],
        engine.card_pack().clone(),
        graph,
        hypothesis,
    )
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let decoded =
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
            .unwrap();
    assert_eq!(decoded, graph);
    let root =
        rebuild(engine, &decoded, &truth(engine, &graph)).expect("independent face-down root");
    assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    root
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: MagicCommand,
    next: u64,
) -> MagicOutcome {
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
    .unwrap();
    let outcome = engine.submit(meta, command.clone());
    assert_eq!(restored.submit(meta, command), outcome);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    outcome
}

fn commit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand, next: u64) {
    let outcome = submit(engine, player, command, next);
    let outcome = if let MagicOutcome::SuspendedPayment(pending) = outcome {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: vizier_magic::ManaPaymentChoice::auto_pay(),
            },
            next + 100,
        )
    } else {
        outcome
    };
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn subject(engine: &MagicEngine, kind: ZoneKind) -> vizier_core::ObjectId {
    let flow = engine.state().active_flow_context().unwrap();
    let owner = (kind == ZoneKind::Hand).then_some(PlayerId(1));
    let candidates = flow
        .objects_in(flow.location(kind, owner).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|object| {
            engine
                .state()
                .active_object(*object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face
                .face_down
                .is_some()
        })
        .collect::<Vec<_>>();
    assert_eq!(candidates.len(), 1);
    candidates[0]
}

fn pass(engine: &mut MagicEngine, next: u64) {
    let player = engine.project(PlayerId(1)).priority.holder.unwrap();
    commit(engine, player, MagicCommand::PassPriority, next);
}

#[test]
fn disguise_and_manifest_roots_turn_up_once_and_replay_for_both_recipients() {
    crate::morph_card_packet_tests::all_canonical_cases_agree_through_player_view();
    crate::morph_phyrexian_packet_tests::mawcor_combat_agrees_through_player_view();
    crate::flip_foundation_tests::flip_foundation_agrees_through_serialized_player_views();
    crate::flip_foundation_tests::pending_and_resolved_flip_rebuild_for_both_recipients();

    for (source, ordinal) in [
        (
            include_str!("testdata/megamorph-blue-turn-up-original.mtg"),
            0,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/disguise-blue-turn-up.mtg"
            ),
            1,
        ),
        (
            include_str!("testdata/manifest-creature-turn-up-probe.mtg"),
            0,
        ),
    ] {
        turn_up_roots(source, 1, ordinal);
    }
}

#[test]
fn foretell_roots_reject_same_turn_then_cast_on_later_turn_with_checkpoint_replay() {
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/foretell-colored-cost.mtg")
            .replace(
                "ee05fc58-1356-4b2f-b9ce-bda8cc716aee",
                "9ef2a604-4053-4ce0-bc08-43d9cc0b15cc",
            )
            .replace("$subject ability printed 2", "$subject ability printed 1");
    assert!(source.contains("9ef2a604-4053-4ce0-bc08-43d9cc0b15cc"));
    assert!(!source.contains("ee05fc58-1356-4b2f-b9ce-bda8cc716aee"));
    let engine = fixture(&source, 1);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut rebuilt = root(&engine, viewer);
        let mut native = engine.clone();
        let mut refusals = Vec::new();
        for current in [&mut native, &mut rebuilt] {
            let object = subject(current, ZoneKind::Exile);
            let outcome = submit(
                current,
                PlayerId(1),
                MagicCommand::CastSpell { object },
                1000,
            );
            let MagicOutcome::Rejected(reason) = outcome else {
                panic!("same-turn refusal: {outcome:?}");
            };
            refusals.push(reason);
        }
        assert_eq!(refusals[0], refusals[1]);
        for next in 1001..1007 {
            pass(&mut native, next);
            pass(&mut rebuilt, next);
        }
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                rebuilt.semantic_reference_graph(player).unwrap(),
                native.semantic_reference_graph(player).unwrap()
            );
        }
        // Rebuild again from the later-turn observation, rather than rely on a
        // root that happened to observe the original Foretell action.
        let mut later = root(&native, viewer);
        for current in [&mut native, &mut rebuilt, &mut later] {
            let object = subject(current, ZoneKind::Exile);
            commit(
                current,
                PlayerId(1),
                MagicCommand::CastSpell { object },
                1010,
            );

            pass(current, 1011);
            pass(current, 1012);
        }
        for player in [PlayerId(1), PlayerId(2)] {
            let expected = native.semantic_reference_graph(player).unwrap();
            assert_eq!(rebuilt.semantic_reference_graph(player).unwrap(), expected);
            assert_eq!(later.semantic_reference_graph(player).unwrap(), expected);
        }
    }
}

#[test]
fn face_down_roots_reject_wrong_profiles_assignments_and_missing_foretell_times() {
    crate::morph_card_packet_tests::morph_refuses_insufficient_generic_and_wrong_colored_payment();
    crate::morph_phyrexian_packet_tests::mawcor_requires_exact_cast_and_turn_up_payments();
    for source in [
        include_str!("testdata/megamorph-blue-turn-up-original.mtg"),
        include_str!("../../../compliance/cases/foundation/02-casting/disguise-blue-turn-up.mtg"),
        include_str!("testdata/manifest-creature-turn-up-probe.mtg"),
        include_str!("testdata/foretell-colored-cost-probe.mtg"),
    ] {
        let engine = fixture(source, 1);
        let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
        let hypothesis = truth(&engine, &graph);
        assert_eq!(hypothesis.opaque_cards.len(), 1);
        let mut missing = hypothesis.clone();
        missing.opaque_cards.clear();
        assert!(rebuild(&engine, &graph, &missing).is_err());
        let mut invalid = graph.clone();
        let row = invalid
            .battlefield
            .iter_mut()
            .chain(invalid.zones.iter_mut().flat_map(|zone| &mut zone.cards))
            .find(|row| {
                matches!(
                    row.representation,
                    SemanticRowRepresentation::OpaqueFaceDown(_)
                )
            })
            .unwrap();
        let SemanticRowRepresentation::OpaqueFaceDown(profile) = &mut row.representation else {
            unreachable!()
        };
        profile.mask_payment = Some(Vec::new());
        assert!(rebuild(&engine, &invalid, &hypothesis).is_err());
        assert!(encode_reference_graph(&invalid).is_err());
        let mut invalid = graph.clone();
        let row = invalid
            .battlefield
            .iter_mut()
            .chain(invalid.zones.iter_mut().flat_map(|zone| &mut zone.cards))
            .find(|row| {
                matches!(
                    row.representation,
                    SemanticRowRepresentation::OpaqueFaceDown(_)
                )
            })
            .unwrap();
        row.foretold_at = if row.foretold_at.is_some() {
            None
        } else {
            Some(vizier_magic::SemanticTimestamp(1))
        };
        assert!(rebuild(&engine, &invalid, &hypothesis).is_err());
        assert!(encode_reference_graph(&invalid).is_err());
        let mut invalid = graph.clone();
        if let Some(row) = invalid
            .zones
            .iter_mut()
            .flat_map(|zone| &mut zone.cards)
            .find(|row| row.foretold_at.is_some())
        {
            row.foretold_at = Some(vizier_magic::SemanticTimestamp(u64::MAX));
            assert!(rebuild(&engine, &invalid, &hypothesis).is_err());
            assert!(encode_reference_graph(&invalid).is_err());
            let mut non_exile = graph.clone();
            let battlefield = non_exile.battlefield.first().unwrap().location;
            non_exile
                .zones
                .iter_mut()
                .flat_map(|zone| &mut zone.cards)
                .find(|row| row.foretold_at.is_some())
                .unwrap()
                .location = battlefield;
            assert!(rebuild(&engine, &non_exile, &hypothesis).is_err());
            assert!(encode_reference_graph(&non_exile).is_err());
        }
    }
}

#[test]
fn disguise_public_ward_roots_preserve_hidden_sources_and_pay_once() {
    let engine = fixture(include_str!("testdata/disguise-ward-paid-probe.mtg"), 4);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut rebuilt = root(&engine, viewer);
        let mut native = engine.clone();
        for next in 1100..1104 {
            pass(&mut native, next);
            pass(&mut rebuilt, next);
        }
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                rebuilt.semantic_reference_graph(player).unwrap(),
                native.semantic_reference_graph(player).unwrap()
            );
        }
    }
}

#[test]
fn manifest_hidden_physical_alternatives_keep_the_same_recipient_graph() {
    let engine = fixture(
        include_str!("testdata/manifest-creature-turn-up-probe.mtg"),
        1,
    );
    let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
    let mut hypothesis = truth(&engine, &graph);
    let handle = *hypothesis.opaque_cards.keys().next().unwrap();
    hypothesis
        .opaque_cards
        .insert(handle, engine.card_pack().id_for_name("Island").unwrap());
    let alternate = rebuild(&engine, &graph, &hypothesis).unwrap();
    assert_eq!(
        alternate.semantic_reference_graph(PlayerId(2)).unwrap(),
        graph
    );
    assert!(
        alternate
            .project(PlayerId(1))
            .actions
            .iter()
            .all(|offer| offer.kind != vizier_magic::VisibleActionKind::ActivateAbility)
    );
}

#[test]
fn foretell_wire_rejects_old_semantics_and_missing_unbound_or_foreign_timing() {
    use prost::Message;
    use vizier_protocol::vizier::recipient::v1::ReferenceGraph;
    let engine = fixture(include_str!("testdata/foretell-colored-cost-probe.mtg"), 1);
    let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
    let message =
        ReferenceGraph::decode(encode_reference_graph(&graph).unwrap().as_slice()).unwrap();
    let row = message
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| row.foretold_at.is_some())
        .unwrap();
    assert!(row.representation.is_none());
    assert!(row.opaque_face_down.is_some());
    for mode in 0..5 {
        let mut changed = message.clone();
        let battlefield = changed.battlefield[0].location;
        let row = changed
            .zones
            .iter_mut()
            .flat_map(|zone| &mut zone.cards)
            .find(|row| row.foretold_at.is_some())
            .unwrap();
        match mode {
            0 => row.foretold_at = None,
            1 => row.foretold_at = Some(u64::MAX),
            2 => row.location = battlefield,
            3 => row.opaque_face_down.as_mut().unwrap().rule = u32::MAX,
            4 => changed.graph_schema = SemanticReferenceGraph::SCHEMA_VERSION - 1,
            _ => unreachable!(),
        }
        assert!(
            decode_reference_graph(&changed.encode_to_vec(), engine.card_pack()).is_err(),
            "mutation {mode}"
        );
    }
}

pub(crate) fn turn_up_roots(source: &str, prefix_actions: usize, ability_ordinal: u32) {
    let engine = fixture(source, prefix_actions);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut rebuilt = root(&engine, viewer);
        let mut native = engine.clone();
        for current in [&mut native, &mut rebuilt] {
            let object = subject(current, ZoneKind::Battlefield);
            commit(
                current,
                PlayerId(1),
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: object,
                        ability_ordinal,
                    },
                },
                1000,
            );
        }
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                rebuilt.semantic_reference_graph(player).unwrap(),
                native.semantic_reference_graph(player).unwrap()
            );
        }
    }
}

#[path = "player_view_cloak_choice_roots.rs"]
pub(crate) mod cloak_choices;
