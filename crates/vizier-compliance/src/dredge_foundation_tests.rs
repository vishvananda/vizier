//! Native and recipient execution share the same canonical dredge fixtures.
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn dredge_foundations_agree_through_player_view() {
    crate::foundation_numeric_unprinted_tests::zero_dredge_replacement_remains_an_exact_private_case();
    compare_cases(&[
        ("foundation/dredge/number-1", 0),
        ("foundation/dredge/number-2", 0),
        ("foundation/dredge/number-3", 0),
        ("foundation/dredge/number-6", 0),
        ("foundation/dredge/declined", 0),
        ("foundation/dredge/insufficient", 0),
        ("foundation/dredge/wrong-zone", 0),
        ("foundation/dredge/opponent-draw", 0),
        ("foundation/dredge/spell-draw", 0),
        ("foundation/dredge/chained-draws", 0),
    ]);
}

pub(crate) fn dredge_exemplars_agree_through_player_view() {
    let compiler = crate::CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/dredge-foundation.jsonl"
    ))
    .unwrap();
    for case in [
        "sets/FUT/dakmor-salvage",
        "sets/MH1/shenanigans",
        "sets/RAV/grave-shell-scarab",
        "sets/RAV/greater-mossdog",
    ] {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../compliance/cases/{case}.mtg"));
        let source = std::fs::read_to_string(file).unwrap();
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let parsed = crate::parse_input(&source, case).unwrap();
            let pack = compiler.compile_fixture(&parsed).unwrap();
            let input = crate::elaborate_input(parsed, &pack).unwrap();
            let executed = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack).unwrap(),
                &input,
                path,
            )
            .unwrap_or_else(|error| panic!("{case} {path:?}: {error}"));
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "{case} {path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            outputs.push(
                crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(outputs[0], outputs[1], "{case}");
    }
}
