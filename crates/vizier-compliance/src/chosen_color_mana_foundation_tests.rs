//! Local paired evidence for entry choices and mana payment through issued handles.
//! Unified integration admission remains the integration owner's certification.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input, execute_fixture,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards_with_sources(
            &[
                "Thriving Bluff",
                "Thriving Grove",
                "Thriving Heath",
                "Thriving Isle",
                "Thriving Moor",
                "Amulet of Vigor",
                "Darkness",
                "Darksteel Citadel",
                "Earthbending Lesson",
                "Fastbond",
                "Fortress Crab",
                "Holy Day",
                "Spatial Contortion",
                "Unknown Shores",
                "Burst of Energy",
                "Coral Merfolk",
                "Exploration",
                "Fog",
                "Reach Through Mists",
                "Shock",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ],
            &[serde_json::from_str(include_str!(
                "../../../fixtures/cards/foundation-chosen-color-mana.jsonl"
            ))
            .unwrap()],
        )
        .unwrap()
    })
}

fn compare_cases(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    for (relative, expected) in cases {
        let source = std::fs::read_to_string(root.join(format!("{relative}.mtg"))).unwrap();
        let check = std::fs::read_to_string(root.join(format!("{relative}.check"))).unwrap();
        compare_source(relative, &source, &check, *expected);
    }
}

fn compare_source(relative: &str, source: &str, check: &str, expected: u8) {
    let parsed = parse_input(source, relative).unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        let executed = match result {
            Ok(executed) => executed,
            Err(error)
                if expected != 0
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                continue;
            }
            Err(error) => panic!("{relative} {path:?}: {error:?}"),
        };
        assert_eq!(
            executed.report.category,
            if expected == 0 {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{relative} {path:?}: {:?}",
            executed.report
        );
        if expected == 0 {
            assert!(executed.report.replay_checked);
            let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for assertion in check
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    text.lines().any(|line| line == assertion),
                    "{relative} {path:?}: missing {assertion}\n{text}"
                );
            }
            observations.push(text);
        }
    }
    if expected == 0 {
        assert_eq!(observations[0], observations[1]);
    }
}

#[test]
fn recorded_mana_handles_unprinted_colorless_and_paid_creature_options() {
    for (name, source, check) in [
        (
            "fixed-or-chosen-all-kinds-generic",
            include_str!("testdata/fixed-or-chosen-all-kinds-generic.mtg"),
            include_str!("testdata/fixed-or-chosen-all-kinds-generic.check"),
        ),
        (
            "fixed-or-chosen-paid-creature-generic",
            include_str!("testdata/fixed-or-chosen-paid-creature-generic.mtg"),
            include_str!("testdata/fixed-or-chosen-paid-creature-generic.check"),
        ),
    ] {
        compare_source(name, source, check, 0);
    }
}

#[test]
fn recorded_color_exact_activation_costs_agree_through_recipients() {
    for (name, source, check) in [
        (
            "recorded-color-creature-paid",
            include_str!("testdata/recorded-color-creature-paid-original.mtg"),
            include_str!("testdata/recorded-color-creature-paid-original.check"),
        ),
        (
            "recorded-color-mana-only-cost",
            include_str!("testdata/recorded-color-mana-only-cost-original.mtg"),
            include_str!("testdata/recorded-color-mana-only-cost-original.check"),
        ),
        (
            "recorded-color-sacrificed",
            include_str!("testdata/recorded-color-sacrificed-original.mtg"),
            include_str!("testdata/recorded-color-sacrificed-original.check"),
        ),
    ] {
        compare_source(name, source, check, 0);
    }
}

pub(crate) fn fixed_or_chosen_foundations_and_exemplar_agree_through_player_views() {
    compare_cases(&[
        ("foundation/04-mana/fixed-or-chosen-fixed", 0),
        ("foundation/04-mana/fixed-or-chosen-chosen", 0),
        ("foundation/04-mana/fixed-or-chosen-paid-creature", 0),
        ("foundation/04-mana/fixed-or-chosen-unrecorded-fixed", 0),
        ("foundation/04-mana/fixed-or-chosen-unoffered", 1),
        ("foundation/04-mana/fixed-or-chosen-excluded-entry", 1),
        ("foundation/04-mana/fixed-or-chosen-one-unit", 1),
        ("foundation/04-mana/fixed-or-chosen-unrecorded-rejected", 1),
        ("sets/JMP/thriving-bluff", 0),
    ]);
}

pub(crate) fn every_fixed_and_recorded_color_agrees_through_player_views() {
    compare_cases(&[("foundation/04-mana/fixed-or-chosen-all-kinds", 0)]);
}

pub(crate) fn entry_choice_and_mana_boundaries_rebuild_for_both_recipients() {
    let source = include_str!("testdata/recorded-mana-root-prefix.mtg");
    let compiler = compiler();
    let parsed = parse_input(source, "fixed-or-chosen-root.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for length in 0..=input.actions.len() {
        let mut prefix = input.clone();
        prefix.actions.truncate(length);
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let engine = if length == 0 {
            fixture.engine
        } else if length == 1 {
            let source = fixture.objects["source"];
            let mut engine = fixture.engine;
            crate::player_view_sequence_tests::submit(
                &mut engine,
                PlayerId(1),
                vizier_magic::MagicCommand::CastSpell { object: source },
            );
            crate::player_view_sequence_tests::pass(&mut engine);
            let player = engine.project(PlayerId(1)).priority.holder.unwrap();
            let outcome = engine.submit(
                vizier_magic::MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id: vizier_core::ClientCommandId(9999),
                    actor: vizier_core::ActorId(u64::from(player.0)),
                    player,
                    base_revision: engine.state().revision(),
                    origin: vizier_magic::CommandOrigin::Player,
                },
                vizier_magic::MagicCommand::PassPriority,
            );
            assert!(
                matches!(outcome, vizier_magic::MagicOutcome::SuspendedModes(_)),
                "{outcome:?}"
            );
            assert!(engine.project(PlayerId(1)).mode.is_some());
            engine
        } else {
            let executed = execute_fixture(fixture, &prefix).unwrap();
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "prefix {length}: {:?}",
                executed.report
            );
            executed.fixture.engine
        };
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine
                .semantic_reference_graph(viewer)
                .expect("export permitted graph");
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let root = MagicEngine::from_semantic_graph(
                MatchId([203; 16]),
                [203; 32],
                engine.card_pack().clone(),
                &decoded,
                &crate::player_view_retained_cost_tests::roots::truth(&engine, &decoded),
            )
            .unwrap_or_else(|error| panic!("prefix {length}, {viewer:?}: {error:?}"));
            let rebuilt = root.semantic_reference_graph(viewer).unwrap();
            assert_eq!(rebuilt.players, graph.players);
            assert_eq!(
                root.project(viewer).mode.map(|mode| mode.modes),
                engine.project(viewer).mode.map(|mode| mode.modes)
            );
            assert_eq!(rebuilt.battlefield.len(), graph.battlefield.len());
        }
    }
}
