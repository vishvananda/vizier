//! Numeric amplify foundation and exact Oracle cases use both command boundaries.
pub(crate) fn amplify_cases_match_native_and_recipient_paths() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut paths = Vec::new();
    for case in [
        "declined",
        "effect-entry",
        "multiplier-1",
        "multiplier-2",
        "multiplier-3",
        "without-keyword",
        "subset",
    ] {
        paths.push(format!("compliance/cases/foundation/amplify/{case}.mtg"));
    }
    for (set, card) in [
        ("LGN", "glowering-rogon"),
        ("LGN", "aven-warhawk"),
        ("LGN", "zombie-brute"),
    ] {
        paths.push(format!("compliance/cases/sets/{set}/{card}.mtg"));
    }
    let sources = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).unwrap())
        .collect::<Vec<_>>();
    let compiler = compiler();
    for (case_path, source) in paths.iter().zip(sources) {
        let parsed = crate::parse_input(std::str::from_utf8(&source).unwrap(), case_path).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = crate::execute_fixture_with_path(
                crate::build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                result.report.category,
                crate::CaseCategory::Legal,
                "{case_path} {path:?}: {:?}",
                result.report
            );
            assert!(result.report.replay_checked);
            observations.push(
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(observations[0], observations[1], "{case_path}");
    }
}

fn compiler() -> crate::CasePackCompiler {
    let exemplars = include_str!("../../../fixtures/cards/amplify-exemplars.jsonl");
    let basics = include_str!("../../../fixtures/cards/vertical-slice.jsonl");
    let mut sources = exemplars
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    sources.extend(
        basics
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
            .filter(|card| {
                ["Plains", "Island", "Swamp", "Mountain", "Forest"].contains(&card.name.as_str())
            }),
    );
    crate::CasePackCompiler::for_oracle_records(sources).unwrap()
}

#[test]
fn unprinted_amplify_instances_and_zero_match_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "amplify-multiple-instances",
            include_bytes!("testdata/amplify-multiple-instances.mtg"),
            include_str!("testdata/amplify-multiple-instances.check"),
        ),
        (
            "amplify-zero",
            include_bytes!("testdata/amplify-zero.mtg"),
            include_str!("testdata/amplify-zero.check"),
        ),
    ]);
}

#[test]
fn hypothetical_amplify_counts_one_multityped_card_only_once() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "amplify-multiplier-3-original",
        include_bytes!("testdata/amplify-multiplier-3-original.mtg"),
        include_str!("testdata/amplify-multiplier-3-original.check"),
    )]);
}
