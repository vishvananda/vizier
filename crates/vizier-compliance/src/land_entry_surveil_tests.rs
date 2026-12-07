//! Land entry can request an ordered subset even when its surveil count exceeds one.

use crate::ExecutionPath;

#[test]
fn hypothetical_lands_preserve_multi_card_surveil_choices() {
    macro_rules! fixture {
        ($variant:literal) => {
            (
                $variant,
                include_bytes!(concat!(
                    "testdata/land-entry-surveil-",
                    $variant,
                    "-generic.mtg"
                ))
                .as_slice(),
                include_str!(concat!(
                    "testdata/land-entry-surveil-",
                    $variant,
                    "-generic.check"
                )),
            )
        };
    }
    let fixtures = [
        fixture!("short-library"),
        fixture!("three-all"),
        fixture!("three-split"),
        fixture!("two-order"),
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
