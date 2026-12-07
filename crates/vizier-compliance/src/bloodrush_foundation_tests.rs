//! Retained proof that the ability-word label is not required for the effect.
use crate::ExecutionPath;

#[test]
fn unlabelled_discard_and_attacker_target_agree_through_both_recipients() {
    let source = include_bytes!("testdata/bloodrush-unlabelled.mtg");
    let expected = include_str!("testdata/bloodrush-unlabelled.check");
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_slice()])
        .expect("compile retained Bloodrush fixture");
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute(source, "bloodrush-unlabelled-retained", path);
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
