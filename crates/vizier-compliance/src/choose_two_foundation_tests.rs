//! Exercise the foundation fixtures through Oracle compilation and the engine.

#[test]
fn activated_modes_and_token_order_agree_through_both_boundaries() {
    use crate::ExecutionPath;
    use crate::adapter::fixture_session_with_path;

    let mut session = fixture_session_with_path();
    for (name, source, check) in [
        (
            "activated-two",
            include_bytes!("testdata/choose-two-activated-two.mtg").as_slice(),
            include_str!("testdata/choose-two-activated-two.check"),
        ),
        (
            "activated-target-lost",
            include_bytes!("testdata/choose-two-activated-target-lost.mtg").as_slice(),
            include_str!("testdata/choose-two-activated-target-lost.check"),
        ),
        (
            "printed-token-order",
            include_bytes!("testdata/choose-two-printed-order.mtg").as_slice(),
            include_str!("testdata/choose-two-printed-order.check"),
        ),
    ] {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = session(source, name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{name} {path:?}: {output}");
            for fact in check.lines().filter(|line| !line.is_empty()) {
                assert!(output.lines().any(|line| line == fact), "{name}: {output}");
            }
        }
    }
}

// The public choose-two-reject-one spell covers printed modal bounds; this
// private activated example additionally exercises the same bound on abilities.
#[test]
fn funded_choose_two_activation_rejects_one_mode_at_both_boundaries() {
    use crate::ExecutionPath;
    let original = include_str!("testdata/choose-two-activated-two.mtg");
    let selected =
        "mode_group 1 = [mode 1, mode 2]; target_group 1 = [$artifact]; target_group 2 = [$land];";
    assert_eq!(original.matches(selected).count(), 1);
    let one_mode = original.replace(
        selected,
        "mode_group 1 = [mode 1]; target_group 1 = [$artifact];",
    );
    let mut session = crate::adapter::fixture_session_with_path();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let legal = session(original.as_bytes(), "choose-two-legal", path);
        assert_eq!(
            legal.code,
            0,
            "{path:?}: {}",
            String::from_utf8_lossy(&legal.output)
        );
        let rejected = session(one_mode.as_bytes(), "choose-two-one-mode", path);
        assert_eq!(
            rejected.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&rejected.output)
        );
        assert_eq!(
            rejected.output, b"chosen mode is not legal for this ability",
            "{path:?}"
        );
    }
}
