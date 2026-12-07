//! Recipient impact: a new typed mana-value choice predicate composes the existing
//! hand discard payment, source snapshot, library reveal and shuffle owners.
//! Paired fixtures cover initialization, payment, resolution and both refusals;
//! independent roots additionally retain the paid activation and pending search.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const MATCHING: &str = include_str!("testdata/transmute-matching-original.mtg");

fn run(source: &str, legal: bool, path: ExecutionPath) -> Option<crate::ExecutedFixture> {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_oracle_sources(include_str!(
            "../../../fixtures/cards/transmute-exemplars.jsonl"
        ))
        .unwrap()
    });
    let parsed = parse_input(source, "transmute contract").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    if !legal
        && input.actions.len() > 1
        && !matches!(
            input.actions.last().unwrap().kind,
            Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Choose(_))
        )
    {
        let mut prefix = input.clone();
        prefix.actions.pop();
        let prior =
            execute_fixture_with_path(build_fixture(&prefix, pack.clone()).unwrap(), &prefix, path)
                .unwrap();
        assert_eq!(
            prior.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            prior.report
        );
        assert_eq!(prior.report.outcomes.len(), prefix.actions.len());
    }
    let result = match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)
    {
        Ok(result) => result,
        Err(error) => {
            assert!(!legal, "{path:?}: {error:?}");
            assert_eq!(path, ExecutionPath::PlayerView);
            assert_eq!(
                error.kind(),
                crate::ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
            return None;
        }
    };
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{path:?}: {:?}",
        result.report
    );
    let rejected = vizier_protocol::vizier::test::compliance::v1::ActionResult::Rejected;
    assert!(
        result.report.outcomes[..input.actions.len() - usize::from(!legal)]
            .iter()
            .all(|row| row.result() != rejected)
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(result.report.outcomes.last().unwrap().result(), rejected);
    }
    Some(result)
}

pub(crate) fn foundations_and_exemplars_agree_through_both_recipients() {
    for (case, expected) in [
        ("foundation/05-effects/transmute-matching-value", 0),
        ("foundation/05-effects/transmute-no-match", 0),
        ("foundation/05-effects/transmute-zero-x", 0),
        ("foundation/05-effects/transmute-zero-value", 0),
        ("foundation/05-effects/transmute-fail-to-find", 0),
        ("foundation/05-effects/transmute-wrong-value", 1),
        ("foundation/05-effects/transmute-hand-only", 1),
        ("foundation/05-effects/transmute-sorcery-speed", 1),
        ("foundation/05-effects/transmute-wrong-mana", 1),
        ("sets/RAV/drift-of-phantasms", 1),
        ("sets/RAV/dimir-infiltrator", 1),
        ("sets/RAV/muddle-the-mixture", 0),
        ("sets/FUT/tolaria-west", 0),
    ] {
        let filename = format!(
            "{}/../../compliance/cases/{case}.mtg",
            env!("CARGO_MANIFEST_DIR")
        );
        let source = std::fs::read_to_string(filename).unwrap();
        let native = run(&source, expected == 0, ExecutionPath::Native);
        let recipient = run(&source, expected == 0, ExecutionPath::PlayerView);
        let input = elaborate_input(
            parse_input(&source, "paired transmute").unwrap(),
            native.as_ref().unwrap().fixture.engine.card_pack(),
        )
        .unwrap();
        if expected == 0 {
            assert_eq!(
                observe(native.as_ref().unwrap(), &input).unwrap(),
                observe(recipient.as_ref().unwrap(), &input).unwrap(),
                "{case}"
            );
        }
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

pub(crate) fn exact_value_filter_reveal_discard_and_rejection_boundaries() {
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = run(MATCHING, true, path).unwrap();
        for player in result.fixture.players.values() {
            assert!(result.fixture.engine.batches().iter().flat_map(|b| &b.events).any(|e| {
                matches!(&e.kind, vizier_magic::state::MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. } if viewer == player && !grants.is_empty())
            }), "the found card is revealed to both players");
        }
        for target in ["low", "high"] {
            let _ = run(
                &MATCHING.replace("choice 0 = $match", &format!("choice 0 = ${target}")),
                false,
                path,
            );
        }
        let source = actions(MATCHING, "A activate $subject ability printed 1 hold;");
        let result = run(&source, true, path).unwrap();
        let parsed = parse_input(&source, "paid transmute").unwrap();
        let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
        let observation = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        assert!(
            observation.contains("$subject.zone = A.graveyard;"),
            "{observation}"
        );
        assert!(
            observation.contains("$match.zone = A.library;"),
            "{observation}"
        );
        for source in [
            include_str!("../../../compliance/cases/sets/RAV/drift-of-phantasms.mtg"),
            include_str!("../../../compliance/cases/sets/RAV/dimir-infiltrator.mtg"),
        ] {
            let _ = run(source, false, path);
        }
    }
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine
                .pending_command_id()
                .unwrap_or_else(|| ClientCommandId(engine.state().revision().0 + 700)),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    );
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
        ),
        "{outcome:?}"
    );
}

fn finish(engine: &mut MagicEngine) {
    for _ in 0..8 {
        if let Some(choice) = engine.pending_object_choice_decision() {
            assert_eq!(choice.candidates.len(), 1);
            submit(
                engine,
                choice.player,
                choice.choose(choice.candidates[0]).unwrap(),
            );
            return;
        }
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        submit(engine, player, MagicCommand::PassPriority);
    }
    panic!("search must suspend within two passes");
}

pub(crate) fn paid_activation_and_library_choice_roundtrip_and_rebuild_for_both_recipients() {
    for suspended in [false, true] {
        let source = actions(MATCHING, "A activate $subject ability printed 1 hold;");
        let mut held = run(&source, true, ExecutionPath::Native)
            .unwrap()
            .fixture
            .engine;
        if suspended {
            for _ in 0..2 {
                let player = held.project(PlayerId(1)).priority.holder.unwrap();
                submit(&mut held, player, MagicCommand::PassPriority);
            }
            assert!(held.pending_object_choice_decision().is_some());
        }
        let restored = MagicEngine::from_serialization_record(
            held.card_pack().clone(),
            held.serialization_record(),
        )
        .unwrap();
        assert_eq!(restored.serialization_record(), held.serialization_record());
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = held.semantic_reference_graph(viewer).unwrap();
            let decoded =
                decode_reference_graph(&encode_reference_graph(&graph).unwrap(), held.card_pack())
                    .unwrap();
            assert_eq!(decoded, graph);
            let truth = crate::player_view_retained_cost_tests::roots::truth(&held, &graph);
            let rebuilt = MagicEngine::from_semantic_graph(
                MatchId([53; 16]),
                [53; 32],
                held.card_pack().clone(),
                &decoded,
                &truth,
            );
            if suspended && viewer == PlayerId(2) {
                assert!(graph.pending && graph.pending_object_choice.is_none());
                assert!(
                    matches!(
                        rebuilt,
                        Err(vizier_magic::SimulationError::IncompleteKnowledge)
                    ),
                    "a private wait must not invent the other player's search continuation"
                );
                continue;
            }
            let mut root = rebuilt.unwrap();
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap().stack,
                graph.stack
            );
            let mut native = held.clone();
            finish(&mut native);
            finish(&mut root);
            for recipient in [PlayerId(1), PlayerId(2)] {
                let actual = native.semantic_reference_graph(recipient).unwrap();
                let rebuilt = root.semantic_reference_graph(recipient).unwrap();
                assert!(actual.stack.is_empty() && rebuilt.stack.is_empty());
                assert_eq!(actual.players, rebuilt.players);
                assert_eq!(
                    actual
                        .recipient_hand
                        .iter()
                        .map(|c| c.definition)
                        .collect::<Vec<_>>(),
                    rebuilt
                        .recipient_hand
                        .iter()
                        .map(|c| c.definition)
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}
