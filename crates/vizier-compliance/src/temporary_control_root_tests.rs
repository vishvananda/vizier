//! Independent recipient roots retain the committed control and untap prefix.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticRootHypothesis,
};

pub(crate) fn execute(slug: &str, first_action_only: bool) -> MagicEngine {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let source = std::fs::read_to_string(root.join(format!(
        "compliance/cases/foundation/05-effects/temporary-control-{slug}.mtg"
    )))
    .unwrap();
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    let parsed = parse_input(&source, "temporary-control-root.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    if first_action_only {
        input.actions.truncate(1);
        let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
            input.actions[0].kind.as_mut()
        else {
            panic!("cast");
        };
        cast.hold = true;
    }
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    let mut engine = executed.fixture.engine;
    if first_action_only {
        for next in 100..108 {
            if engine.pending_object_group_decision().is_some() {
                return engine;
            }
            let player = engine.project(PlayerId(1)).priority.holder.unwrap();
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
        panic!("scry did not suspend");
    }
    engine
}

pub(crate) fn hypothesis(engine: &MagicEngine, viewer: PlayerId) -> SemanticRootHypothesis {
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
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
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, cards(ZoneKind::Hand));
    }
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    for snapshot in &graph.snapshots {
        if !matches!(
            snapshot.incarnation,
            vizier_magic::SemanticIncarnation::Departed(_)
        ) {
            continue;
        }
        let Some(definition) = snapshot.representation.card_definition() else {
            continue;
        };
        if let Some(successor) = graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .find(|row| row.representation.card_definition() == Some(definition))
        {
            hypothesis
                .successors
                .insert(snapshot.handle, successor.handle);
        }
    }
    hypothesis
}

fn answer_empty(engine: &mut MagicEngine) {
    let choice = engine.pending_object_group_decision().unwrap();
    let player = choice.player;
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine.pending_command_id().unwrap(),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: Vec::new(),
        },
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "{outcome:?}"
    );
    // Keeping two cards opens the top-order decision; keep that order too.
    if let Some(choice) = engine.pending_object_group_decision() {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: engine.pending_command_id().unwrap(),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: choice.candidates,
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

pub(crate) fn scry_after_control_and_untap_rebuilds_both_recipient_roots() {
    let engine = execute("scry", true);
    assert!(engine.pending_object_group_decision().is_some());
    let effects = engine.state().active_effects().count();
    assert!(effects > 0);
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let graph = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        assert_eq!(
            graph.visible_library.len(),
            usize::from(viewer == PlayerId(1))
        );
        let restored = MagicEngine::from_semantic_graph(
            MatchId([131; 16]),
            [132; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis(&engine, viewer),
        );
        let mut root = if viewer == PlayerId(1) {
            restored.expect("decision recipient root")
        } else {
            // The opponent cannot reconstruct a private unanswered choice.
            assert!(matches!(
                restored,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
            let mut completed = engine.clone();
            answer_empty(&mut completed);
            let graph = completed.semantic_reference_graph(viewer).unwrap();
            MagicEngine::from_semantic_graph(
                MatchId([131; 16]),
                [132; 32],
                engine.card_pack().clone(),
                &graph,
                &hypothesis(&completed, viewer),
            )
            .unwrap()
        };
        assert_eq!(root.state().active_effects().count(), effects);
        if viewer == PlayerId(1) {
            answer_empty(&mut root);
            assert_eq!(
                root.state().active_effects().count(),
                effects,
                "control was not applied twice"
            );
        }
    }
}

pub(crate) fn borrowed_haste_expires_at_cleanup() {
    for (slug, present) in [("attack", true), ("cleanup", false)] {
        let engine = execute(slug, false);
        let haste = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        let with_haste = engine
            .state()
            .active_objects()
            .filter(|(object, row)| {
                matches!(row.role, vizier_magic::state::ObjectRole::Permanent(_))
                    && engine
                        .current_characteristics(*object)
                        .unwrap()
                        .keywords
                        .contains(&haste)
            })
            .count();
        assert_eq!(with_haste, usize::from(present));
        if !present {
            assert_eq!(engine.state().active_effects().count(), 0);
        }
    }
}
