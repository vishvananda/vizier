//! Magic owns CR 509.1c and the static operation; no new state or continuation.
//! These paired cases check both serialized recipient views and independent
//! roots at setup and each command, including blitz payment, damage and death.
//! Local recipient support is tested; unified integration admission is unverified.
use crate::ExecutionPath;
use std::path::Path;

fn compare(paths: &[String]) {
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    compare_in(root, paths);
}

fn compare_in(root: &Path, paths: &[String]) {
    let sources = paths
        .iter()
        .map(|path| std::fs::read_to_string(root.join(format!("{path}.mtg"))).unwrap())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/foundation/required-block-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources_with_oracle(
        &sources.iter().map(String::as_bytes).collect::<Vec<_>>(),
        &oracle,
    )
    .unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let expected = std::fs::read_to_string(root.join(format!("{path}.check"))).unwrap();
        let code = u8::from(expected.starts_with("illegal;"));
        let mut observations = Vec::new();
        for boundary in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let input = match boundary {
                ExecutionPath::Native => source.clone(),
                ExecutionPath::PlayerView => {
                    source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
                }
            };
            let result = execute(input.as_bytes(), path, boundary);
            let observation = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, code, "{boundary:?} {path}: {observation}");
            if code == 0 {
                for fact in expected.lines().filter(|line| line.contains(" = ")) {
                    assert!(
                        observation.lines().any(|line| line == fact),
                        "{boundary:?} {path}: missing {fact}\n{observation}"
                    );
                }
                observations.push(observation);
            } else {
                // Prove the attack was accepted and the intended final block
                // declaration was refused, rather than an earlier action.
                let prefix = input.split_once("  B block").unwrap().0;
                let prefix = format!("{prefix}}}\n");
                let allowed = execute(prefix.as_bytes(), path, boundary);
                assert_eq!(
                    allowed.code,
                    0,
                    "{boundary:?} {path} prefix: {}",
                    String::from_utf8_lossy(&allowed.output)
                );
            }
        }
        if code == 0 {
            assert_eq!(observations[0], observations[1], "{path}");
        }
    }
}

#[test]
fn a_named_local_subject_resolves_its_own_block_requirement() {
    compare_in(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/testdata")),
        &["required-block-named-subject-generic".into()],
    );
}

fn foundation(slugs: &[&str]) {
    compare(
        &slugs
            .iter()
            .map(|slug| format!("foundation/03-combat/required-block-{slug}"))
            .collect::<Vec<_>>(),
    );
}

pub(crate) fn required_blocks_and_competing_requirements_agree_through_recipients() {
    foundation(&[
        "rejects-omission",
        "one-is-enough",
        "split-required-attackers",
        "rejects-redundant-blocks",
    ]);
}

pub(crate) fn optional_and_impossible_blocks_agree_through_recipients() {
    foundation(&[
        "competing",
        "unable-near-miss",
        "evasion-near-miss",
        "menace-near-miss",
    ]);
}

pub(crate) fn menace_named_subject_and_costs_agree_through_recipients() {
    foundation(&[
        "menace-pair",
        "ordinary-near-miss",
        "named-subject",
        "cost-near-miss",
    ]);
}

pub(crate) fn static_exemplars_agree_through_recipients() {
    compare(&[
        "sets/DOM/gaea-s-protector".into(),
        "sets/DSK/fear-of-being-hunted".into(),
        "sets/SHM/inescapable-brute".into(),
    ]);
}
