//! Bounded library inspection uses the native domain and preserves private waits.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input, execute_fixture,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic::{MagicEngine, SimulationError};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const INCLUSIVE: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/bounded-recruitment-inclusive.mtg"
);

#[test]
fn bounded_recruitment_choices_and_declines_agree_through_both_dispatchers() {
    let compiler = CasePackCompiler::new().unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let corpus = root.join("../../compliance/cases/foundation/05-effects");
    let archive = root.join("src/testdata");
    for (directory, name) in [
        (&corpus, "inclusive"),
        (&corpus, "below"),
        (&corpus, "artifact"),
        (&corpus, "decline"),
        (&corpus, "no-match"),
        (&archive, "below"),
        (&archive, "artifact"),
        (&archive, "zero"),
    ] {
        let filename = format!("bounded-recruitment-{name}");
        let source = std::fs::read_to_string(directory.join(format!("{filename}.mtg"))).unwrap();
        let check = std::fs::read_to_string(directory.join(format!("{filename}.check"))).unwrap();
        let parsed = parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap_or_else(|error| panic!("{name}, {path:?}: {error:?}"));
            assert_eq!(
                result.report.category,
                CaseCategory::Legal,
                "{name}, {path:?}: {:?}",
                result.report
            );
            assert!(result.report.replay_checked);
            let observed = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for line in check.lines().skip(1).filter(|line| !line.is_empty()) {
                assert!(
                    observed.lines().any(|fact| fact == line),
                    "{name}: {line}\n{observed}"
                );
            }
            observations.push(observed);
        }
        assert_eq!(observations[0], observations[1], "{name}");
    }
}

#[test]
fn bounded_recruitment_rejects_a_matching_nonpermanent() {
    let source = include_bytes!("testdata/bounded-recruitment-nonpermanent.mtg");
    let mut run = crate::adapter::fixture_session_with_path();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = run(source, "bounded-recruitment-nonpermanent.mtg", path);
        assert_eq!(result.code, 1, "{path:?}: {:?}", result.output);
    }
}

#[test]
fn bounded_recruitment_inspection_roundtrips_and_rebuilds_only_for_its_chooser() {
    let compiler = CasePackCompiler::new().unwrap();
    let parsed = parse_input(INCLUSIVE, "bounded-recruitment-root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for length in 0..=input.actions.len() {
        let mut prefix = input.clone();
        prefix.actions.truncate(length);
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let engine = if length == 0 {
            fixture.engine
        } else if length == 1 {
            let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Activate(action)) =
                prefix.actions[0].kind.as_mut()
            else {
                panic!("bounded recruitment activation");
            };
            action.hold = true;
            let mut engine = execute_fixture(fixture, &prefix).unwrap().fixture.engine;
            for _ in 0..2 {
                let player = engine.project(PlayerId(1)).priority.holder.unwrap();
                crate::player_view_sequence_tests::submit(
                    &mut engine,
                    player,
                    vizier_magic::MagicCommand::PassPriority,
                );
            }
            assert!(engine.pending_object_choice_decision().is_some());
            engine
        } else {
            let result = execute_fixture(fixture, &prefix).unwrap();
            assert_eq!(result.report.category, CaseCategory::Legal);
            result.fixture.engine
        };
        let restored =
            MagicEngine::from_serialization_record(pack.clone(), engine.serialization_record())
                .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let decoded =
                decode_reference_graph(&encode_reference_graph(&graph).unwrap(), &pack).unwrap();
            assert_eq!(decoded, graph);
            let root = MagicEngine::from_semantic_graph(
                MatchId([234; 16]),
                [234; 32],
                pack.clone(),
                &decoded,
                &crate::player_view_retained_cost_tests::roots::truth(&engine, &decoded),
            );
            if length == 1 && viewer == PlayerId(2) {
                assert!(graph.pending && graph.pending_object_choice.is_none());
                assert!(graph.visible_library.is_empty());
                assert!(matches!(root, Err(SimulationError::IncompleteKnowledge)));
                continue;
            }
            let mut root =
                root.unwrap_or_else(|error| panic!("prefix {length}, {viewer:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
            if length == 1 {
                let pending = graph.pending_object_choice.as_ref().unwrap();
                assert_eq!(pending.inspected.len(), 1);
                assert!(pending.chosen.is_empty() && pending.ordered_inspection.is_empty());
                let decision = root.pending_object_choice_decision().unwrap();
                let command = decision.choose(decision.candidates[0]).unwrap();
                crate::player_view_sequence_tests::submit(&mut root, viewer, command);
                assert!(
                    root.semantic_reference_graph(viewer)
                        .unwrap()
                        .pending_object_choice
                        .is_none()
                );
                let mut tampered = decoded.clone();
                tampered.pending_object_choice.as_mut().unwrap().inspected[0].owner = PlayerId(2);
                assert!(
                    MagicEngine::from_semantic_graph(
                        MatchId([235; 16]),
                        [235; 32],
                        pack.clone(),
                        &tampered,
                        &crate::player_view_retained_cost_tests::roots::truth(&engine, &decoded),
                    )
                    .is_err()
                );
            }
        }
    }
}
