//! Modular composes the existing entry replacement, source-death observation,
//! last-known counter query and optional targeted placement. The compiler owns
//! keyword expansion; `source_counter_transfer` owns its typed program decoder.
//! These canonical positive and negative fixtures audit both wire-round-tripped
//! recipient views and independent roots at every issued action/continuation,
//! including payment, target announcement and optional resolution.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn run_case(relative: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    const NAMES: &[&str] = &[
        "Arcbound Bruiser",
        "Arcbound Hybrid",
        "Arcbound Prototype",
        "Arcbound Worker",
        "Arcbound Stinger",
        "Sliver Construct",
        "Grizzly Bears",
        "Millstone",
        "Murder",
        "Final Death",
        "Unsummon",
    ];
    let compiler = COMPILER.get_or_init(|| {
        let additional = include_str!("../../../fixtures/cards/foundation-modular.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect::<Vec<_>>();
        CasePackCompiler::for_named_cards_with_sources(
            &[NAMES, &["Plains", "Island", "Swamp", "Mountain", "Forest"]].concat(),
            &additional,
        )
        .unwrap()
    });
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = root.join(format!("compliance/cases/{relative}"));
    let source = std::fs::read_to_string(path.with_extension("mtg")).unwrap();
    let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
    let parsed = parse_input(&source, relative).unwrap();
    let pack = compiler
        .compile_fixture_with_candidates(
            &parsed,
            &NAMES
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>(),
        )
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let category = if expected.starts_with("illegal;") {
        CaseCategory::Illegal
    } else {
        CaseCategory::Legal
    };
    let mut observations = Vec::new();
    for mode in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, mode)
                .unwrap();
        assert_eq!(
            executed.report.category, category,
            "{relative} {mode:?}: {:?}",
            executed.report
        );
        if category == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    text.lines().any(|line| line == fact),
                    "{relative} {mode:?}: missing {fact}\n{text}"
                );
            }
            observations.push(text);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1], "{relative}");
    }
}

pub(crate) fn entry_numbers_and_independent_instances_agree_through_player_view() {
    for slug in ["entry-1", "entry-2", "entry-3"] {
        run_case(&format!("foundation/05-effects/modular-{slug}"));
    }
    hypothetical_combinations_agree_through_player_view();
}

fn hypothetical_combinations_agree_through_player_view() {
    let cases: [(&[u8], &str); 2] = [
        (
            include_bytes!("testdata/modular-entry-0.mtg"),
            include_str!("testdata/modular-entry-0.check"),
        ),
        (
            include_bytes!("testdata/modular-multiple-instances.mtg"),
            include_str!("testdata/modular-multiple-instances.check"),
        ),
    ];
    let mut execute =
        crate::adapter::fixture_session_for_sources(&cases.map(|(source, _)| source)).unwrap();
    for (source, expected) in cases {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source, "modular-hypothetical", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
        }
    }
}

pub(crate) fn death_last_known_choice_and_near_misses_agree_through_player_view() {
    crate::dash_modular_packet_tests::identical_modular_sources_keep_distinct_successors_in_root_audit();
    for slug in [
        "last-known",
        "declines",
        "rejects-nonartifact",
        "rejects-noncreature",
        "exile-is-not-death",
        "bounce-is-not-death",
        "other-death",
        "target-leaves",
    ] {
        run_case(&format!("foundation/05-effects/modular-{slug}"));
    }
}

pub(crate) fn exemplars_agree_through_player_view() {
    crate::dash_modular_packet_tests::arcbound_lancer();
    crate::dash_modular_packet_tests::arcbound_stinger();
    crate::dash_modular_packet_tests::modular_entry_and_flying_precede_death();

    for relative in [
        "sets/DST/arcbound-bruiser",
        "sets/DST/arcbound-hybrid",
        "sets/DST/arcbound-worker",
        "sets/MH2/arcbound-prototype",
    ] {
        run_case(relative);
    }
}
