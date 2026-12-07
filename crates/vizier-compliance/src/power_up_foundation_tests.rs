//! Exact excess reductions and independent Power-up abilities on one object.

use crate::ExecutionPath;

#[test]
fn hypothetical_power_up_reductions_and_abilities_agree_on_both_paths() {
    macro_rules! fixture {
        ($variant:literal) => {
            (
                $variant,
                include_bytes!(concat!("testdata/power-up-", $variant, "-generic.mtg")).as_slice(),
                include_str!(concat!("testdata/power-up-", $variant, "-generic.check")),
            )
        };
    }
    let fixtures = [
        fixture!("colored-excess"),
        fixture!("colorless-excess"),
        fixture!("independent"),
    ];
    let sources = fixtures.map(|(_, source, _)| source);
    let mut run = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in fixtures {
        let native = run(source, name, ExecutionPath::Native);
        let recipient = run(source, name, ExecutionPath::PlayerView);
        let observation = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{name}: {observation}");
        assert_eq!(recipient.code, native.code, "{name}");
        assert_eq!(recipient.output, native.output, "{name}");
        for expected in check.lines() {
            assert!(
                observation.lines().any(|line| line == expected),
                "{name}: {observation}"
            );
        }
    }
}

#[test]
fn both_hypothetical_power_up_abilities_reject_reuse_independently() {
    let original = include_str!("testdata/power-up-independent-generic.mtg");
    let expected = include_str!("testdata/power-up-independent-generic.check");
    let (prefix, close) = original.rsplit_once('}').unwrap();
    assert!(close.trim().is_empty());
    let repeated =
        |ordinal| format!("{prefix}  A activate $subject ability printed {ordinal};\n}}\n");
    let first = repeated(1);
    let second = repeated(2);
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        ("power-up-fresh-abilities", original.as_bytes(), expected),
        ("power-up-repeat-first", first.as_bytes(), "illegal;\n"),
        ("power-up-repeat-second", second.as_bytes(), "illegal;\n"),
    ]);
}
