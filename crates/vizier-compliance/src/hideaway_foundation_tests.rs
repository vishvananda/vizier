//! Hideaway uses issued choices and the existing unused zone-capture proof.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

macro_rules! case {
    ($slug:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/hideaway-",
                $slug,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/hideaway-",
                $slug,
                ".check"
            )),
        )
    };
}

#[test]
fn hideaway_native_and_recipient_cases_match_at_every_boundary() {
    for (source, check) in [
        case!("linked-return"),
        case!("empty-library"),
        case!("inspect-five"),
        // Hideaway 5 has no admitted printed source in this cardpack. Preserve
        // the exact historical quantity proof while the public case uses the
        // admitted Watcher for Tomorrow Hideaway 4 printing.
        (
            include_str!("testdata/hideaway-inspect-five-synthetic.mtg"),
            include_str!("testdata/hideaway-inspect-five-synthetic.check"),
        ),
        case!("inspect-four"),
        case!("short-library"),
        (
            include_str!("testdata/hideaway-zero.mtg"),
            include_str!("testdata/hideaway-zero.check"),
        ),
        case!("rejects-uninspected"),
    ] {
        prove(source, check);
    }
}

fn prove(source: &str, check: &str) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Watcher for Tomorrow",
        "Unsummon",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Maze of Ith",
    ])
    .unwrap();
    let parsed = parse_input(source, "hideaway-proof.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let legal = check.starts_with("legal;");
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        if !legal && path == ExecutionPath::PlayerView {
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            let before = execute_fixture_with_path(
                build_fixture(&prefix, pack.clone()).unwrap(),
                &prefix,
                path,
            )
            .unwrap();
            assert_eq!(before.report.category, CaseCategory::Legal);
            assert_eq!(before.report.outcomes.len(), prefix.actions.len());
            assert!(before.report.replay_checked);
            if let Err(error) = &result {
                assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
                continue;
            }
        }
        let result = result.unwrap_or_else(|error| panic!("{path:?}: {error:?}"));
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        if legal {
            assert!(result.report.replay_checked);
        }
        let observation = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for assertion in check.lines().skip(1).filter(|line| !line.is_empty()) {
            assert!(
                observation.lines().any(|line| line == assertion),
                "{path:?}: {assertion}\n{observation}"
            );
        }
        if legal {
            if let Some(native) = &native {
                assert_eq!(native, &observation);
            } else {
                native = Some(observation);
            }
        }
    }
}
