//! Recipient impact: typed Awaken action and alternative casting form, using the
//! shared target/payment kernel and Magic's canonical permanent layer owner.
//! These exact positive and negative fixtures execute through both recipients,
//! serialized `PlayerViews`, issued action and payment handles. Independent roots
//! and checkpoint proofs live beside vizier-magic's Awaken owner. Local proof
//! does not certify the separately pinned integration lane.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

fn compare(source: &str, expected: &str, compiler: &CasePackCompiler) {
    let parsed = parse_input(source, "awaken-foundation.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let category = if expected.starts_with("illegal;") {
        CaseCategory::Illegal
    } else {
        CaseCategory::Legal
    };
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed = match execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        ) {
            Ok(executed) => executed,
            Err(error) => {
                assert_eq!(
                    category,
                    CaseCategory::Illegal,
                    "{path:?}: {error}\n{source}"
                );
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "coverage failure: {error}"
                );
                continue;
            }
        };
        assert_eq!(
            executed.report.category, category,
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        if category == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            let output = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
            for assertion in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                let found = if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !output
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    output.lines().any(|line| line == assertion)
                };
                assert!(found, "{path:?}: missing {assertion}\n{output}");
            }
            observations.push(output);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
}

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/", $path, ".check")),
        )
    };
}

pub(crate) fn awaken_foundations_and_exemplars_agree_through_serialized_player_views() {
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/awaken-foundation.jsonl"
    ))
    .unwrap();
    for (source, expected) in [
        case!("foundation/02-casting/awaken-animation-haste"),
        case!("foundation/02-casting/awaken-discard-continuation"),
        case!("foundation/02-casting/awaken-base-removes-shared-target"),
        case!("foundation/02-casting/awaken-hand-land"),
        case!("foundation/02-casting/awaken-insufficient-cost"),
        case!("foundation/02-casting/awaken-land-target-fizzles"),
        case!("foundation/02-casting/awaken-land-target-illegal"),
        case!("foundation/02-casting/awaken-normal-without-land"),
        case!("foundation/02-casting/awaken-original-target-illegal"),
        case!("foundation/02-casting/awaken-repeated-animation"),
        case!("foundation/02-casting/awaken-wrong-controller"),
        // Keep the exact artifact Forest and unprinted Awaken 0 regressions.
        (
            include_str!("testdata/awaken-repeated-animation-original.mtg"),
            include_str!("testdata/awaken-repeated-animation-original.check"),
        ),
        (
            include_str!("testdata/awaken-zero-counter-original.mtg"),
            include_str!("testdata/awaken-zero-counter-original.check"),
        ),
        case!("sets/BFZ/clutch-of-currents"),
        case!("sets/BFZ/coastal-discovery"),
        case!("sets/BFZ/ruinous-path"),
        case!("sets/BFZ/scatter-to-the-winds"),
    ] {
        compare(source, expected, &compiler);
    }
}
