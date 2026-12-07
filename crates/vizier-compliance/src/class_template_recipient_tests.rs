//! Execute generated templates and mutants through both recipients using one shared proof owner.
use crate::ExecutionPath;

#[derive(serde::Deserialize)]
struct GeneratedCase {
    id: String,
    source: String,
    check: String,
    must_pass: bool,
    #[serde(default)]
    must_be_legal: bool,
}

#[derive(serde::Deserialize)]
struct Proof {
    cases: Vec<GeneratedCase>,
    oracle: Vec<vizier_content_magic::CardSource>,
}

pub(crate) fn prove(generate: &str, expected_oracles: usize, expected_cases: usize) {
    let output = std::process::Command::new("python3")
        .args(["-c", generate])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .output()
        .expect("generate the class cases at this tree");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let proof: Proof = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(proof.oracle.len(), expected_oracles);
    assert_eq!(
        proof
            .cases
            .iter()
            .filter(|case| case.id.starts_with("set."))
            .count(),
        expected_cases
    );
    let sources = proof
        .cases
        .iter()
        .map(|case| case.source.as_bytes())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &proof.oracle).unwrap();
    for case in &proof.cases {
        let native = run(case.source.as_bytes(), &case.id, ExecutionPath::Native);
        let recipient = run(case.source.as_bytes(), &case.id, ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("recipient", &recipient)] {
            assert!(
                result.code <= 2,
                "{boundary} {}: {}",
                case.id,
                String::from_utf8_lossy(&result.output)
            );
            if case.must_be_legal {
                assert_eq!(
                    result.code,
                    0,
                    "{boundary} {}: {}",
                    case.id,
                    String::from_utf8_lossy(&result.output)
                );
            }
            let output = String::from_utf8_lossy(&result.output);
            let matches = if case.check.starts_with("illegal;") {
                result.code == 1
            } else {
                result.code == 0
                    && case
                        .check
                        .lines()
                        .filter(|line| line.contains(" = "))
                        .all(|fact| output.lines().any(|line| line.trim() == fact.trim()))
            };
            assert_eq!(
                matches, case.must_pass,
                "{boundary} {}: {}\nexpected:\n{}",
                case.id, output, case.check
            );
        }
        assert_eq!(native.code, recipient.code, "{}", case.id);
        if native.code == 0 {
            assert_eq!(native.output, recipient.output, "{}", case.id);
        }
    }
}
