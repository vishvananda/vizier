//! Shared upkeep spell-history behavior is checked on Oracle-compiled subjects.
use crate::{CaseCategory, ExecutionPath};

const SUFFIXES: [&str; 8] = [
    "zero",
    "one",
    "two",
    "three",
    "opponent-two",
    "split-one-each",
    "back-zero",
    "back-one",
];

fn compiler() -> crate::CasePackCompiler {
    crate::CasePackCompiler::for_named_cards(&[
        "Generic Quiet Human // Generic Busy Wolf",
        "Grizzled Outcasts // Krallenhorde Wantons",
        "Mountain",
        "Healing Salve",
    ])
    .unwrap()
}

fn run(source: &str, name: &str, compiler: &crate::CasePackCompiler) -> String {
    let parsed = crate::parse_input(source, name).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let result = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{name}: {:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap()
}

fn cases() -> Vec<std::path::PathBuf> {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    SUFFIXES
        .iter()
        .map(|suffix| root.join(format!("foundation/07-turn/upkeep-transform-{suffix}.mtg")))
        .collect()
}

pub(crate) fn foundation_agrees_through_player_view() {
    let cases = cases();
    let sources = cases
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(
        &sources.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    )
    .unwrap();
    for (path, source) in cases.iter().zip(&sources) {
        let native = run(source, path.to_str().unwrap(), ExecutionPath::Native);
        let recipient = run(source, path.to_str().unwrap(), ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{}: {}",
            path.display(),
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{}: {}",
            path.display(),
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{}", path.display());
    }
}

pub(crate) fn exemplar_sequence_transforms_both_ways_on_generic_subject() {
    let source = include_str!(
        "../../../compliance/cases/sets/ISD/grizzled-outcasts-krallenhorde-wantons.mtg"
    )
    .replace(
        "Grizzled Outcasts // Krallenhorde Wantons",
        "Generic Quiet Human // Generic Busy Wolf",
    );
    let output = run(&source, "exemplar-sequence", &compiler());
    assert!(output.contains("$subject.name = \"Generic Quiet Human\";"));
    assert!(output.contains("A.life = 16;"));
}

pub(crate) fn upkeep_history_and_pending_transform_rebuild_for_both_recipients() {
    use crate::player_view_sequence_tests::{checkpoint, pass, rebuild};
    let compiler = compiler();
    for suffix in ["zero", "two", "split-one-each"] {
        let source = std::fs::read_to_string(
            cases()
                .into_iter()
                .find(|path| {
                    path.file_name().unwrap() == format!("upkeep-transform-{suffix}.mtg").as_str()
                })
                .unwrap(),
        )
        .unwrap();
        let parsed = crate::parse_input(&source, "upkeep-root").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let fixture = crate::build_fixture(&input, pack).unwrap();
        let mut engine = fixture.engine;
        for stage in 0..=2 {
            for player in engine.players() {
                let graph = engine.semantic_reference_graph(player).unwrap();
                let root = rebuild(&engine, &graph).unwrap();
                assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
                let restored = checkpoint(&engine);
                assert_eq!(restored.semantic_reference_graph(player).unwrap(), graph);
                if stage == 2 && suffix != "split-one-each" {
                    let mut native = checkpoint(&engine);
                    let mut rebuilt = root;
                    pass(&mut native);
                    pass(&mut native);
                    pass(&mut rebuilt);
                    pass(&mut rebuilt);
                    for viewer in engine.players() {
                        assert_eq!(
                            rebuilt.semantic_reference_graph(viewer).unwrap(),
                            native.semantic_reference_graph(viewer).unwrap()
                        );
                    }
                }
            }
            if stage < 2 {
                pass(&mut engine);
            }
        }
    }
}

pub(crate) fn intervening_if_is_rechecked_before_transform_resolution() {
    use crate::player_view_sequence_tests::pass;
    let source =
        include_str!("../../../compliance/cases/foundation/07-turn/upkeep-transform-zero.mtg");
    let parsed = crate::parse_input(source, "upkeep-recheck").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let object = fixture.objects["subject"];
    let mut engine = fixture.engine;
    let initial_face = engine
        .state()
        .active_object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    pass(&mut engine);
    pass(&mut engine);
    let before = engine.state().rules_key();
    let mut record = engine.compacted_serialization_record().unwrap();
    let mut state = record.state.serialization_record();
    let root = state.root_game;
    state
        .instances
        .get_mut(root)
        .unwrap()
        .players
        .values_mut()
        .next()
        .unwrap()
        .turn_usage
        .previous_turn_spells_cast = 1.into();
    record.state = vizier_magic::MagicState::from_serialization_record(state);
    record.journal_base_state = Some(record.state.clone());
    let mut engine =
        vizier_magic::MagicEngine::from_serialization_record(engine.card_pack().clone(), record)
            .unwrap();
    assert_ne!(engine.state().rules_key(), before);
    pass(&mut engine);
    pass(&mut engine);
    assert_eq!(
        engine
            .state()
            .active_object(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .face,
        initial_face
    );
}

/// Preserve the forced ordinary-transform instruction alongside the printed
/// Werewolf's optional attempt. The latter does not offer impossible choices.
#[test]
fn ordinary_transform_instruction_cannot_turn_a_daybound_permanent() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "private.daybound.mandatory_ordinary_transform",
        include_bytes!("testdata/day-night-other-transform-original.mtg").as_slice(),
        include_str!("testdata/day-night-other-transform-original.check"),
    )]);
}
