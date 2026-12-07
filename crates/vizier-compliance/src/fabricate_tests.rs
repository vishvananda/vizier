//! Both recipients execute the same Oracle-compiled foundation and continuations.
use crate::ExecutionPath;

#[test]
fn hypothetical_fabricate_zero_agrees_on_both_paths() {
    let source = include_str!("testdata/fabricate-hypothetical-zero.mtg");
    let expected = include_str!("testdata/fabricate-hypothetical-zero.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(source.as_bytes(), "fabricate-zero", ExecutionPath::Native);
    let recipient = run(
        source.as_bytes(),
        "fabricate-zero",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for assertion in expected.lines().filter(|line| !line.is_empty()) {
        let holds = if let Some(key) = assertion.strip_suffix(" = absent;") {
            !output
                .lines()
                .any(|line| line.starts_with(&format!("{key} = ")))
        } else {
            output.lines().any(|line| line == assertion)
        };
        assert!(holds, "missing {assertion}:\n{output}");
    }
}

#[test]
fn two_intrinsic_fabricate_abilities_keep_separate_resolution_decisions() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "fabricate-independent-instances-original",
        include_bytes!("testdata/fabricate-independent-instances-original.mtg").as_slice(),
        include_str!("testdata/fabricate-independent-instances-original.check"),
    )]);
}
