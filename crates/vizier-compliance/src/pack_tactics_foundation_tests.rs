//! Entering combat does not declare an attack, including on another defender.

use crate::ExecutionPath;

#[test]
fn entering_attacking_does_not_trigger_the_entering_creatures_attack_ability() {
    macro_rules! fixture {
        ($name:literal) => {
            (
                $name,
                include_bytes!(concat!("testdata/pack-tactics-", $name, "-generic.mtg")).as_slice(),
                include_str!(concat!("testdata/pack-tactics-", $name, "-generic.check")),
            )
        };
    }
    let fixtures = [fixture!("hand-attacker"), fixture!("entry-defender")];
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
