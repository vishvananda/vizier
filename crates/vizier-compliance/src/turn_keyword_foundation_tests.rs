//! Conditional keyword grants retain native replay and both recipient paths.

use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn assert_case(slug: &str, named: &[&str]) {
    assert_case_with_compiler(slug, &CasePackCompiler::for_named_cards(named).unwrap());
}

fn assert_case_with_compiler(slug: &str, compiler: &CasePackCompiler) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let source = std::fs::read_to_string(root.join(format!("{slug}.mtg"))).unwrap();
    let expected = std::fs::read_to_string(root.join(format!("{slug}.check"))).unwrap();
    let parsed = parse_input(&source, slug).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{path:?}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
        let observation = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in expected.lines().filter(|line| !line.is_empty()) {
            assert!(
                observation.lines().any(|line| line == assertion),
                "{path:?}: missing {assertion}\n{observation}"
            );
        }
        observations.push(observation);
    }
    assert_eq!(observations[0], observations[1]);
}

pub(crate) fn exemplars_match_through_both_recipients() {
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-turn-first-strike-exemplars.jsonl"
    ))
    .unwrap();
    for slug in [
        "sets/ECL/feisty-spikeling",
        "sets/GRN/fresh-faced-recruit",
        "sets/ONE/duelist-of-deep-faith",
        "sets/WAR/pouncing-lynx",
    ] {
        assert_case_with_compiler(slug, &compiler);
    }
}

pub(crate) fn active_turn_grants_only_to_source_through_both_recipients() {
    assert_case("foundation/03-combat/turn-first-strike-active", &[]);
}

pub(crate) fn inactive_turn_grants_nothing_through_both_recipients() {
    assert_case("foundation/03-combat/turn-first-strike-inactive", &[]);
}

pub(crate) fn current_controller_not_owner_defines_your_turn_through_both_recipients() {
    assert_case("foundation/03-combat/turn-first-strike-controller", &[]);
}

pub(crate) fn changeling_composes_with_turn_keyword_through_both_recipients() {
    assert_case("foundation/03-combat/turn-first-strike-changeling", &[]);
}
