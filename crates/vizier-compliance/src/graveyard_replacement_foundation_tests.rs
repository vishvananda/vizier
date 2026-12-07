//! Checkpoint and independent-root evidence for graveyard replacement choices.

#[test]
fn graveyard_replacements_resume_in_native_and_player_view() {
    let cases = [
        (
            "runesword-death-replacement-order.mtg",
            include_bytes!("../../../compliance/cases/foundation/05-effects/runesword-death-replacement-order.mtg").as_slice(),
            include_str!("../../../compliance/cases/foundation/05-effects/runesword-death-replacement-order.check"),
        ),
        (
            "graveyard-replacement-chooses-return-to-hand.mtg",
            include_bytes!("../../../compliance/cases/foundation/05-effects/graveyard-replacement-chooses-return-to-hand.mtg").as_slice(),
            include_str!("../../../compliance/cases/foundation/05-effects/graveyard-replacement-chooses-return-to-hand.check"),
        ),
    ];
    let mut run =
        crate::adapter::fixture_session_for_sources(&cases.map(|(_, input, _)| input)).unwrap();
    for (name, input, expected) in cases {
        let native = run(input, name, crate::ExecutionPath::Native);
        let recipient = run(input, name, crate::ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            assert_eq!(
                result.code,
                0,
                "{name}: {}",
                String::from_utf8_lossy(&result.output)
            );
        }
        assert_eq!(native.output, recipient.output, "{name}");
        let observed = std::str::from_utf8(&native.output).unwrap();
        for fact in expected.lines().skip(1) {
            assert!(
                observed.lines().any(|line| line == fact),
                "{name}: missing {fact}"
            );
        }
    }
}
