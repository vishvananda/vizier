//! Retained proof of the hypothetical two-card Heroic scry instruction.
use crate::ExecutionPath;

#[test]
fn ordered_two_card_heroic_scry_agrees_through_both_recipients() {
    let source = include_bytes!("testdata/heroic-scry-two.mtg");
    let expected = include_str!("testdata/heroic-scry-two.check");
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_slice()])
        .expect("compile retained Heroic fixture");
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute(source, "heroic-scry-two-retained", path);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{path:?}: {output}");
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: missing {fact}: {output}"
            );
        }
        observations.push(result.output);
    }
    assert_eq!(observations[0], observations[1]);
}
