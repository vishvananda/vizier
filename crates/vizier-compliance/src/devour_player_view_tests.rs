//! Numeric devour foundation and exact Oracle cases use both command boundaries.
pub(super) fn compare_devour_cases() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut paths = Vec::new();
    for case in [
        "declined",
        "effect-entry",
        "multiplier-1",
        "multiplier-2",
        "multiplier-3",
        "without-keyword",
    ] {
        paths.push(format!("compliance/cases/foundation/devour/{case}.mtg"));
    }
    for case in ["devour-multiple-instances", "devour-zero"] {
        paths.push(format!("crates/vizier-compliance/src/testdata/{case}.mtg"));
    }
    for (set, card) in [
        ("ALA", "thunder-thrash-elder"),
        ("ALA", "predator-dragon"),
        ("ARB", "gorger-wurm"),
        ("CON", "gluttonous-slime"),
    ] {
        paths.push(format!("compliance/cases/sets/{set}/{card}.mtg"));
    }
    let sources = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).unwrap())
        .collect::<Vec<_>>();
    let compiler = compiler();
    for (path, source) in paths.iter().zip(sources) {
        let parsed = crate::parse_input(std::str::from_utf8(&source).unwrap(), path).unwrap();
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
            assert_eq!(result.report.category, crate::CaseCategory::Legal);
            assert!(result.report.replay_checked);
            observations.push(
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap(),
            );
        }
        assert_eq!(observations[0], observations[1], "{path}");
        if path.starts_with("crates/") {
            let check = std::fs::read_to_string(root.join(path).with_extension("check")).unwrap();
            for fact in check.lines() {
                if let Some(prefix) = fact.strip_suffix(" = absent;") {
                    assert!(
                        !observations[0].lines().any(|line| line.starts_with(prefix)),
                        "{path}: expected {fact}"
                    );
                } else {
                    assert!(
                        observations[0].lines().any(|line| line == fact),
                        "{path}: missing {fact}"
                    );
                }
            }
        }
    }
}

fn compiler() -> crate::CasePackCompiler {
    let exemplars = include_str!("../../../fixtures/cards/devour-exemplars.jsonl");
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
    crate::CasePackCompiler::for_named_cards_with_sources(&["Eager Cadet", "Gloomwidow"], &sources)
        .unwrap()
}
