//! Recipient impact: Increment composes `SpellCast`, `SpellManaSpent` and source
//! counter proposals, adding a typed Object/Int intervening condition binding.
//! Paired positive/negative fixtures exercise issued cast/payment actions and
//! wire-round-tripped views for both players. Independent roots below cover
//! initial state, captured payment, source growth/departure and resolution.
//! Owners: `content::increment` and `game::trigger_condition::parameters`.
use crate::ExecutionPath;

#[path = "increment_root_tests.rs"]
mod roots;

#[test]
fn increment_foundations_and_exemplars_agree_through_both_recipients() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut paths = std::fs::read_dir(root.join("compliance/cases/foundation/increment"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "mtg"))
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 17);
    paths.push(root.join("crates/vizier-compliance/src/testdata/increment-multiple-instances.mtg"));
    paths.extend(
        ["hungry-graffalon", "cuboid-colony", "textbook-tabulator"]
            .map(|slug| root.join(format!("compliance/cases/sets/SOS/{slug}.mtg"))),
    );
    paths.sort();
    let sources = paths
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect::<Vec<_>>();
    let oracle = include_str!("../../../fixtures/cards/foundation-increment-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &sources.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        &oracle,
    )
    .unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let native = run(source, path.to_str().unwrap(), ExecutionPath::Native);
        let recipient = run(source, path.to_str().unwrap(), ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            assert_eq!(
                result.code,
                0,
                "{}: {}",
                path.display(),
                String::from_utf8_lossy(&result.output)
            );
        }
        assert_eq!(native.output, recipient.output, "{}", path.display());
        let output = String::from_utf8_lossy(&native.output);
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        for assertion in expected.lines().filter(|line| !line.is_empty()) {
            let holds = if let Some(key) = assertion.strip_suffix(" = absent;") {
                !output
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} = ")))
            } else {
                output.lines().any(|line| line == assertion)
            };
            assert!(holds, "{}: missing {assertion}\n{output}", path.display());
        }
    }
}
