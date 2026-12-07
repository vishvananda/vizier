//! Native and wire-round-tripped recipient execution of the same retrace fixtures.
pub(crate) fn retrace_foundations_and_exemplars_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/retrace-repeat-instant", 0),
        ("foundation/02-casting/retrace-instant-opponent-turn", 0),
        ("foundation/02-casting/retrace-repeat-sorcery", 0),
        ("foundation/02-casting/retrace-hand", 0),
        ("foundation/02-casting/retrace-countered", 0),
    ]);
    compare_exemplars();
}

pub(crate) fn retrace_refusals_are_rules_rejections_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/retrace-near-miss", 1),
        ("foundation/02-casting/retrace-nonland", 1),
        ("foundation/02-casting/retrace-missing-land", 1),
        ("foundation/02-casting/retrace-insufficient-mana", 1),
        ("foundation/02-casting/retrace-foreign-land", 1),
        ("foundation/02-casting/retrace-foreign-spell", 1),
        ("foundation/02-casting/retrace-timing", 1),
    ]);
}

fn compare_exemplars() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/retrace-exemplars.jsonl"
    ))
    .unwrap();
    for (name, source) in [
        (
            "flame-jab",
            include_str!("../../../compliance/cases/sets/EVE/flame-jab.mtg"),
        ),
        (
            "oona-s-grace",
            include_str!("../../../compliance/cases/sets/EVE/oona-s-grace.mtg"),
        ),
        (
            "raven-s-crime",
            include_str!("../../../compliance/cases/sets/EVE/raven-s-crime.mtg"),
        ),
        (
            "throes-of-chaos",
            include_str!("../../../compliance/cases/sets/MH1/throes-of-chaos.mtg"),
        ),
    ] {
        let parsed = crate::parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "{name} {path:?}: {:?}",
                executed.report.diagnostic
            );
            outputs.push(
                crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(outputs[0], outputs[1], "{name}");
    }
}
