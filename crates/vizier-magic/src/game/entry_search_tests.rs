//! Exercise both recipients through the external wire crate's engine instance.
use mtg::state::{MagicEventKind, PriorityState, ZoneKind};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire as mtg;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

pub(in crate::game) fn optional_entry_search_preserves_choices_views_and_replay() {
    for (accept, find, eligible) in [
        (false, false, true),
        (true, false, true),
        (true, true, true),
        (true, false, false),
    ] {
        let mut engine = board(eligible);
        let initial = engine.state().clone();
        let source = engine.card_pack().id_for_name("Generic Recruiter").unwrap();
        let land = engine
            .card_pack()
            .id_for_name("Generic Library Land")
            .unwrap();
        boundary(&engine, &[source], &[land], false, eligible);
        let object = engine
            .state()
            .active_objects()
            .find(|(_, row)| {
                row.representation
                    .card_like()
                    .and_then(mtg::state::CardLikeRepresentation::card_definition)
                    == Some(source)
            })
            .unwrap()
            .0;
        assert!(matches!(
            submit(&mut engine, A, mtg::MagicCommand::CastSpell { object }),
            mtg::MagicOutcome::Committed(_)
        ));
        boundary(&engine, &[], &[land], false, eligible);
        pass(&mut engine);
        pass(&mut engine);
        pass(&mut engine);
        pass(&mut engine);
        boundary(&engine, &[], &[land], false, eligible);
        let decision = engine
            .pending_object_choice_decision()
            .expect("optional search prompt");
        assert_eq!(decision.candidates.len(), 1);
        let old_revision = decision.expected_revision;
        let stale_cancel = decision.cancel();
        let command = if accept {
            decision.choose(decision.candidates[0]).unwrap()
        } else {
            decision.cancel()
        };
        let outcome = submit(&mut engine, A, command);
        if accept && eligible {
            assert!(
                matches!(outcome, mtg::MagicOutcome::SuspendedObjectChoice(_)),
                "{outcome:?}"
            );
            assert!(
                engine
                    .pending_object_choice_decision()
                    .unwrap()
                    .expected_revision
                    > old_revision
            );
            assert!(matches!(
                submit(&mut engine, A, stale_cancel),
                mtg::MagicOutcome::Rejected(_)
            ));
            boundary(&engine, &[], &[land], true, eligible);
            let decision = engine.pending_object_choice_decision().unwrap();
            let command = if find {
                decision.choose(decision.candidates[0]).unwrap()
            } else {
                decision.cancel()
            };
            assert!(matches!(
                submit(&mut engine, A, command),
                mtg::MagicOutcome::Committed(_)
            ));
        } else {
            assert!(
                matches!(outcome, mtg::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
        }
        let land_cards = [land];
        boundary(
            &engine,
            if find { &land_cards } else { &[] },
            if find { &[] } else { &land_cards },
            false,
            eligible,
        );
        assert!(engine.semantic_reference_graph(A).unwrap().stack.is_empty());
        let shuffles = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
            .count();
        assert_eq!(shuffles, usize::from(accept));
        assert_eq!(
            mtg::MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            *engine.state()
        );
    }
}

fn board(eligible: bool) -> mtg::MagicEngine {
    let text = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004715", "name":"Generic Recruiter", "layout":"normal", "mana_cost":"{0}", "type_line":"Creature — Scout", "power":"1", "toughness":"2", "oracle_text":"When this creature enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004716", "name":"Generic Library Land", "layout":"normal", "type_line": if eligible { "Basic Land — Forest" } else { "Land — Forest" }, "oracle_text": if eligible { "" } else { "{T}: Add {G}." }}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&text);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let cards = [
        ("Generic Recruiter", ZoneKind::Hand),
        ("Generic Library Land", ZoneKind::Library),
    ]
    .map(|(name, zone)| mtg::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: A,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    mtg::MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack,
        &mtg::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn boundary(
    engine: &mtg::MagicEngine,
    hand: &[vizier_content_magic::CardDefId],
    library: &[vizier_content_magic::CardDefId],
    inspected: bool,
    eligible: bool,
) {
    let restored = mtg::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    for viewer in [A, B] {
        let cursor = mtg::recipient::ObservationCursor::new(
            mtg::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: mtg::recipient::CURSOR_SCHEMA,
            },
            mtg::recipient::Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let view = engine
            .player_view(
                &mut mtg::ViewerProjection::for_player_view(viewer, 71),
                cursor,
                |player, kind| {
                    Some(mtg::SemanticLocation {
                        region: mtg::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .expect("entry search PlayerView");
        let bytes = mtg::encode_player_view(&view).unwrap();
        assert_eq!(
            mtg::decode_player_view(&bytes, engine.card_pack()).unwrap(),
            view
        );
        let graph = view.recipient().graph();
        assert_eq!(
            graph
                .pending_object_choice
                .as_ref()
                .is_some_and(|choice| !choice.inspected.is_empty()),
            inspected && viewer == A,
            "only an accepted search exposes library candidates to its chooser: viewer={viewer:?}, decision={:?}, pending={:?}, zones={:?}",
            engine.pending_object_choice_decision(),
            graph.pending_object_choice,
            graph.zones
        );
        let basic = engine
            .card_pack()
            .id_for_name("Generic Library Land")
            .unwrap();
        let visible_basic = view
            .view()
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .any(|card| card.definition == basic);
        assert_eq!(
            visible_basic,
            hand.contains(&basic) || (inspected && viewer == A),
            "only the chooser inspects the library; the recruited land is revealed to both recipients"
        );
        let mut hypothesis = mtg::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        hypothesis.hands.insert(A, hand.to_vec());
        hypothesis.hands.insert(B, Vec::new());
        hypothesis.libraries.insert(A, library.to_vec());
        hypothesis.libraries.insert(B, Vec::new());
        let result = mtg::MagicEngine::from_semantic_graph(
            engine.match_id(),
            [71; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        );
        if graph.pending
            && graph
                .decision_control
                .is_some_and(|control| control.authority != viewer)
        {
            assert!(matches!(
                result,
                Err(mtg::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let mut root = result
                .unwrap_or_else(|error| panic!("entry search root for {viewer:?}: {error:?}"));
            let rebuilt = root.semantic_reference_graph(viewer).unwrap();
            assert_eq!(rebuilt.players, graph.players);
            assert_eq!(rebuilt.turn, graph.turn);
            assert_eq!(rebuilt.stack.len(), graph.stack.len());
            assert_eq!(rebuilt.pending, graph.pending);
            resume_root(&mut root, viewer, basic, eligible);
        }
    }
}

fn resume_root(
    root: &mut mtg::MagicEngine,
    viewer: PlayerId,
    basic: vizier_content_magic::CardDefId,
    eligible: bool,
) {
    let pending = root.pending_object_choice_decision().is_some();
    let shuffles = |engine: &mtg::MagicEngine| {
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
            .count()
    };
    let before = shuffles(root);
    for _ in 0..2 {
        let Some(decision) = root.pending_object_choice_decision() else {
            break;
        };
        let command = decision.choose(decision.candidates[0]).unwrap();
        let outcome = submit(root, viewer, command);
        assert!(
            matches!(
                outcome,
                mtg::MagicOutcome::Committed(_) | mtg::MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(root.pending_object_choice_decision().is_none());
    if pending {
        assert_eq!(shuffles(root) - before, 1);
        let resolved = root.semantic_reference_graph(viewer).unwrap();
        assert!(resolved.stack.is_empty());
        assert_eq!(
            resolved
                .recipient_hand
                .iter()
                .any(|card| card.definition == basic),
            eligible
        );
    }
}

fn submit(
    engine: &mut mtg::MagicEngine,
    player: PlayerId,
    command: mtg::MagicCommand,
) -> mtg::MagicOutcome {
    engine.submit(
        mtg::MagicCommandMeta {
            match_id: engine.match_id(),
            actor: ActorId(u64::from(player.0)),
            command_id: engine
                .pending_command_id()
                .unwrap_or(ClientCommandId(engine.state().revision().0 + 100)),
            player,
            base_revision: engine.state().revision(),
            origin: mtg::CommandOrigin::Player,
        },
        command,
    )
}

fn pass(engine: &mut mtg::MagicEngine) {
    let PriorityState::Window { holder, .. } = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
    else {
        panic!("priority");
    };
    let outcome = submit(engine, holder, mtg::MagicCommand::PassPriority);
    assert!(
        matches!(
            outcome,
            mtg::MagicOutcome::Committed(_) | mtg::MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
}
