//! Preserve the original isolated qualified-hexproof targeting case.
#[test]
fn synthetic_hexproof_from_blue_rejects_opposing_spell() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "sporeweb-hexproof-blue-original",
        include_bytes!("testdata/sporeweb-hexproof-blue-original.mtg").as_slice(),
        include_str!("testdata/sporeweb-hexproof-blue-original.check"),
    )]);
}

#[test]
fn exact_synthetic_hexproof_color_controls_remain_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "the original friendly blue and opposing red interactions",
            include_bytes!("testdata/hexproof-from-color-near-misses-original.mtg"),
            include_str!("testdata/hexproof-from-color-near-misses-original.check"),
        ),
        (
            "the original opposing blue and red spell is ineligible",
            include_bytes!("testdata/hexproof-from-colored-multicolor-original.mtg"),
            include_str!("testdata/hexproof-from-colored-multicolor-original.check"),
        ),
    ]);
}

#[test]
fn hypothetical_hexproof_from_red_is_what_refuses_the_opposing_spell() {
    use crate::ExecutionPath;
    let original = include_str!("testdata/hexproof-from-red-spell.mtg");
    let check = include_str!("testdata/hexproof-from-red-spell.check");
    assert_eq!(check.trim(), "illegal;");
    let protection = " oracle_text = \"Hexproof from red\";";
    assert_eq!(original.matches(protection).count(), 1);
    let control = original.replace(protection, "");
    let mut session =
        crate::adapter::fixture_session_for_sources(&[original.as_bytes(), control.as_bytes()])
            .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let rejected = session(original.as_bytes(), "protected-red-target", path);
        assert_eq!(
            rejected.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&rejected.output)
        );
        let message = std::str::from_utf8(&rejected.output).unwrap();
        match path {
            ExecutionPath::Native => assert_eq!(message, "no_legal_targets"),
            ExecutionPath::PlayerView => assert!(
                message
                    .starts_with("PlayerView action binding: InvalidAction; intent=Some(CastSpell")
            ),
        }
        let legal = session(control.as_bytes(), "unprotected-red-target", path);
        assert_eq!(
            legal.code,
            0,
            "{path:?}: {}",
            String::from_utf8_lossy(&legal.output)
        );
        let observation = std::str::from_utf8(&legal.output).unwrap();
        for fact in [
            "$hostile.zone = B.graveyard;",
            "$subject.power = 3;",
            "$subject.toughness = 9;",
        ] {
            assert!(
                observation.lines().any(|line| line == fact),
                "{path:?}: {fact}"
            );
        }
    }
}
