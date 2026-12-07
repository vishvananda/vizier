//! A local token creator compiles training even when its own card lacks the keyword.

#[test]
fn token_training_is_independent_of_creator_keywords() {
    use crate::ExecutionPath;

    let source = include_bytes!("testdata/training-created-token-original.mtg").as_slice();
    let check = include_str!("testdata/training-created-token-original.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, "token training", ExecutionPath::Native);
    let recipient = run(source, "token training", ExecutionPath::PlayerView);
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(recipient.code, 0, "{:?}", recipient.output);
    assert_eq!(output.as_bytes(), recipient.output.as_slice());
    for fact in check.lines() {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

#[test]
fn untapped_anthem_training_originals_preserve_both_power_orderings() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "training tapped power positive original",
            include_bytes!("testdata/training-tapped-power-positive-original.mtg").as_slice(),
            include_str!("testdata/training-tapped-power-positive-original.check"),
        ),
        (
            "training tapped power near miss original",
            include_bytes!("testdata/training-tapped-power-near-miss-original.mtg").as_slice(),
            include_str!("testdata/training-tapped-power-near-miss-original.check"),
        ),
    ]);
}
