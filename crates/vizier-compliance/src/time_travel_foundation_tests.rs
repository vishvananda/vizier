//! Exercise exact foundation checks natively and through both recipient views.
pub(crate) fn time_travel_foundations_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let names = [
        "mixed_choices",
        "pending_atomic",
        "eligibility_near_miss",
        "suspended_choices",
        "repeated",
        "last_suspend_counter",
    ];
    let cases = names.map(|name| {
        let path = root.join(format!(
            "compliance/cases/foundation/time-travel/{name}.mtg"
        ));
        (
            name,
            std::fs::read(&path).unwrap(),
            std::fs::read_to_string(path.with_extension("check")).unwrap(),
        )
    });
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let mut failures = Vec::new();
    for (name, source, check) in cases {
        let mut outputs = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(&source, name, path);
            let output = String::from_utf8(result.output).unwrap();
            if result.code != 0 {
                failures.push(format!("{name} {path:?}: {output}"));
                continue;
            }
            for expected in check.lines().filter(|line| !line.is_empty()) {
                if if let Some(prefix) = expected.strip_suffix(" = absent;") {
                    output
                        .lines()
                        .any(|line| line.starts_with(&format!("{prefix} = ")))
                } else {
                    !output.lines().any(|line| line == expected)
                } {
                    failures.push(format!("{name} {path:?}: missing {expected}"));
                }
            }
            outputs.push(output);
        }
        if outputs.len() == 2 {
            assert_eq!(outputs[0], outputs[1], "{name}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn time_travel_exemplars_agree_through_player_view() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = ["all-of-history-all-at-once", "wibbly-wobbly-timey-wimey"].map(|name| {
        let path = root.join(format!("compliance/cases/sets/WHO/{name}.mtg"));
        (
            name,
            std::fs::read(&path).unwrap(),
            std::fs::read_to_string(path.with_extension("check")).unwrap(),
        )
    });
    let oracle = include_str!("../../../fixtures/cards/time-travel.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (name, source, check) in cases {
        let native = run(&source, name, crate::ExecutionPath::Native);
        let recipient = run(&source, name, crate::ExecutionPath::PlayerView);
        for (path, result) in [("Native", &native), ("PlayerView", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{name} {path}: {output}");
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{name} {path}: missing {expected}"
                );
            }
        }
        assert_eq!(native.output, recipient.output, "{name}");
    }
}

#[test]
fn repeated_time_travel_within_one_resolution_sees_prior_batches() {
    let source = include_str!("testdata/time-travel-repeated-within-resolution.mtg");
    let result = crate::execute_source(
        source.as_bytes(),
        "time-travel-repeated-within-resolution.mtg",
    );
    let output = String::from_utf8_lossy(&result.output);
    assert_eq!(result.code, 0, "{output}");
    assert!(
        !output
            .lines()
            .any(|line| line.starts_with("$prop.counter[\"time\"] = ")),
        "the first two of three iterations remove the only counters: {output}"
    );
    assert!(
        output.lines().any(|line| line == "stack.objects = [];"),
        "{output}"
    );
}
