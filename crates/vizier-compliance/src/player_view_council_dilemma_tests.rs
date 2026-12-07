//! Canonical fixtures execute identically through native and recipient adapters.
fn compare(names: &[&str]) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = names
        .iter()
        .map(|name| {
            let path = format!("compliance/cases/{name}.mtg");
            let source = std::fs::read_to_string(root.join(&path)).unwrap();
            let check = std::fs::read_to_string(root.join(&path).with_extension("check")).unwrap();
            (path, source, check)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/council-dilemma-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<vizier_content_magic::CardSource>(line).unwrap())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (path, source, check) in cases {
        let audited = source.replacen("tags = [", "tags = [\"boundary:recipient-root-order\", ", 1);
        assert_ne!(audited, source);
        let native = run(source.as_bytes(), &path, crate::ExecutionPath::Native);
        let recipient = run(audited.as_bytes(), &path, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("recipient", &recipient)] {
            assert_eq!(
                result.code,
                0,
                "{boundary} {path}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        assert_eq!(native.output, recipient.output, "{path}");
        let output = String::from_utf8_lossy(&native.output);
        for fact in check.lines().filter(|line| line.contains(" = ")) {
            if let Some(key) = fact.trim().strip_suffix(" = absent;") {
                assert!(
                    !output
                        .lines()
                        .any(|line| line.starts_with(&format!("{key} = "))),
                    "{path}: expected absent {key}"
                );
            } else {
                assert!(
                    output.lines().any(|line| line.trim() == fact.trim()),
                    "{path}: missing {fact}\n{output}"
                );
            }
        }
    }
}

pub(crate) fn numeric_ballots_and_near_misses_agree_through_both_adapters() {
    compare(&[
        "foundation/voting/dilemma-all-counter-votes",
        "foundation/voting/dilemma-all-token-votes",
        "foundation/voting/dilemma-controller-starts-voting",
        "foundation/voting/dilemma-counter-life-tie",
        "foundation/voting/dilemma-counter-token-tie",
        "foundation/voting/dilemma-no-counter-votes",
        "foundation/voting/dilemma-unrelated-entry",
    ]);
}
pub(crate) fn completed_ballot_payoffs_agree_through_both_adapters() {
    compare(&[
        "foundation/voting/dilemma-money-preserves-voter-identity",
        "foundation/voting/dilemma-opponent-resources",
        "foundation/voting/dilemma-rejects-controller-without-ownership",
        "foundation/voting/dilemma-short-discard-hand",
        "foundation/voting/dilemma-short-sacrifice-domain",
        "foundation/voting/dilemma-unanimous-discard",
        "foundation/voting/dilemma-unanimous-extra-turns",
        "foundation/voting/dilemma-unanimous-sacrifice",
        "foundation/voting/dilemma-voter-owned-control",
    ]);
}
pub(crate) fn canonical_exemplars_agree_through_both_adapters() {
    compare(&[
        "sets/CN2/capital-punishment",
        "sets/CN2/expropriate",
        "sets/CN2/lieutenants-of-the-guard",
        "sets/CN2/orchard-elemental",
    ]);
}
