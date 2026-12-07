//! Native and recipient paths use the same conditional modal choices and numeric IR.
use crate::{CaseCategory, ExecutionPath};

pub(crate) fn commander_modes_cover_control_and_cast_time_choices() {
    let compiler = crate::CasePackCompiler::for_oracle_sources("").unwrap();
    for (name, illegal) in [
        ("both", false),
        ("draw", false),
        ("mill", false),
        ("zero", false),
        ("ordinary-near-miss", true),
        ("opponent-near-miss", true),
        ("hand-near-miss", true),
        ("phased-near-miss", true),
        ("stolen", false),
        ("departed", false),
    ] {
        let source = std::fs::read_to_string(format!(
            "{}/../../compliance/cases/foundation/05-effects/commander-modes-{name}.mtg",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let parsed = crate::parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = crate::execute_fixture_with_path(fixture, &input, path)
                .unwrap_or_else(|error| panic!("{name} {path:?}: {error:?}"));
            assert_eq!(
                executed.report.category,
                if illegal {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                },
                "{name} {path:?}: {:?}",
                executed.report
            );
            if !illegal {
                assert!(executed.report.replay_checked);
                observations.push(
                    crate::serialize_observation(&crate::observe(&executed, &input).unwrap())
                        .unwrap(),
                );
            }
        }
        if observations.len() == 2 {
            assert_eq!(observations[0], observations[1], "{name}");
        }
    }
}
