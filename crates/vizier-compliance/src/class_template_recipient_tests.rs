//! Execute captured printed cases and mutants through both recipients using one proof owner.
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

pub(crate) fn prove(
    fixture: &str,
    expected_oracles: usize,
    expected_cases: usize,
    expected_total: usize,
    expected_mutants: usize,
) {
    let proof: Proof = serde_json::from_str(fixture).expect("captured class proof fixture");
    assert_eq!(proof.oracle.len(), expected_oracles);
    assert_eq!(proof.cases.len(), expected_total);
    assert_eq!(
        proof.cases.iter().filter(|case| !case.must_pass).count(),
        expected_mutants
    );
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
