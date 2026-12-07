//! Tribute's exact positive and negative-history fixtures agree through both recipients,
//! serialized views, issued choices, independent roots and checkpoint continuations.
//! This local packet proof does not certify the separately pinned integration lane.
use crate::ExecutionPath;

pub(in crate::execute) fn tribute_foundations_agree_through_both_views() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = [
        "foundation/tribute/paid",
        "foundation/tribute/declined",
        "testdata/tribute-zero-paid",
        "testdata/tribute-zero-declined",
        "testdata/tribute-larger-number",
        "testdata/tribute-unrelated-counters",
        "foundation/tribute/effect-entry",
        "foundation/tribute/departed-source",
        "foundation/tribute/new-incarnation",
        "sets/BNG/snake-of-the-golden-grove",
        "sets/BNG/nessian-demolok",
        "sets/BNG/siren-of-the-fanged-coast",
        "sets/BNG/thunder-brute",
    ]
    .map(|case| {
        let path = if case.starts_with("testdata/") {
            format!("crates/vizier-compliance/src/{case}")
        } else {
            format!("compliance/cases/{case}")
        };
        let source = std::fs::read_to_string(root.join(format!("{path}.mtg"))).unwrap();
        let check = std::fs::read_to_string(root.join(format!("{path}.check"))).unwrap();
        let audited = source.replace(
            "\"tribute\"",
            "\"tribute\", \"boundary:recipient-root-order\"",
        );
        assert_ne!(source, audited);
        (path, source, audited, check)
    });
    let sources = cases
        .iter()
        .map(|(_, source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/tribute-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (path, source, audited, check) in cases {
        let native = run(source.as_bytes(), &path, ExecutionPath::Native);
        assert_eq!(
            native.code,
            0,
            "{path}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(audited.as_bytes(), &path, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            0,
            "{path}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output, "{path}");
        let output = String::from_utf8(native.output).unwrap();
        for assertion in check.lines().filter(|s| !s.is_empty() && *s != "legal;") {
            assert!(
                output.lines().any(|line| line == assertion),
                "{path}: missing {assertion}: {output}"
            );
        }
    }
}
