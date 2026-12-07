//! Paired graft fixtures execute the typed counter move and its optional continuation.
use crate::{
    CasePackCompiler, ExecutionPath, build_fixture, elaborate_input, execute_fixture_with_path,
    observe, parse_input, serialize_observation,
};
fn run_case(slug: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let relative = if slug.starts_with("sets/") {
        slug.to_owned()
    } else {
        format!("foundation/05-effects/graft-{slug}")
    };
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards_with_sources(
            &[
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
                "Simic Initiate",
                "Llanowar Reborn",
                "Memnite",
                "Giant Growth",
                "Grizzly Bears",
                "Elvish Lookout",
                "Sol Ring",
                "Unsummon",
            ],
            &include_str!("../../../fixtures/cards/foundation-graft.jsonl")
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect::<Vec<_>>(),
        )
        .unwrap()
    });
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let path = if slug.starts_with("hypothetical-") {
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testdata"))
            .join(format!("graft-{slug}"))
    } else {
        root.join(relative)
    };
    let source = std::fs::read_to_string(path.with_extension("mtg")).unwrap();
    let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
    let parsed = parse_input(&source, slug).unwrap();
    let pack = compiler
        .compile_fixture_with_candidates(
            &parsed,
            &["Simic Initiate".into(), "Llanowar Reborn".into()],
        )
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    for mode in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed = execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap_or_else(|error| panic!("{slug}: {error:?}")),
            &input,
            mode,
        )
        .unwrap_or_else(|error| panic!("{slug} {mode:?}: {error:?}"));
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{slug} {mode:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            let matches = if fact.contains(".counter[") && fact.ends_with(" = absent;") {
                let prefix = fact.trim_end_matches(" = absent;");
                !text.lines().any(|line| line.starts_with(prefix))
            } else {
                text.lines().any(|line| line == fact)
            };
            assert!(matches, "{slug} {mode:?}: missing {fact}\n{text}");
        }
    }
}
pub(crate) fn entry_numbers_self_exclusion_and_land_source() {
    for slug in ["entry-0", "entry-1", "entry-3", "land-entry", "land-source"] {
        run_case(slug);
    }
    run_case("hypothetical-entry-0");
    run_case("hypothetical-land-entry");
}
pub(crate) fn optional_movement_and_near_misses() {
    for slug in [
        "moves-one",
        "declines",
        "opponent-entry",
        "noncreature-miss",
        "empty-donor",
        "donor-leaves",
        "receiver-leaves",
    ] {
        run_case(slug);
    }
}

pub(crate) fn independent_graft_instances() {
    run_case("multiple-entry");
    run_case("multiple-instances");
    run_case("hypothetical-multiple-entry");
    run_case("hypothetical-multiple-instances");
    run_case("nontargeted-receiver");
}

pub(crate) fn canonical_exemplars_through_both_recipients() {
    run_case("sets/DIS/simic-initiate");
    run_case("sets/FUT/llanowar-reborn");
}
