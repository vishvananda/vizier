//! Compile the canonical exemplars independently of publication's candidate selection.

pub(crate) fn compare_exemplars() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let oracle = include_str!("../../../fixtures/cards/bolster-foundation-exemplars.jsonl");
    let compiler = super::CasePackCompiler::for_oracle_sources(oracle).unwrap();
    for (set, case, name) in [
        ("DTK", "dromoka-s-gift", "Dromoka's Gift"),
        ("DTK", "echoes-of-the-kin-tree", "Echoes of the Kin Tree"),
        ("FRF", "cached-defenses", "Cached Defenses"),
        ("FRF", "honor-s-reward", "Honor's Reward"),
    ] {
        let source =
            std::fs::read_to_string(root.join(format!("compliance/cases/sets/{set}/{case}.mtg")))
                .unwrap();
        let parsed = crate::parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(
                executed.report.category,
                crate::CaseCategory::Legal,
                "{name}, {path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked);
            observations.push(crate::observe(&executed, &input).unwrap());
        }
        assert_eq!(observations[0], observations[1], "{name}");
    }
}
