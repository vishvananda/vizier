//! Parsed Aura procedures agree through both execution recipients.
#[test]
fn attached_aura_procedures_agree_through_both_recipients() {
    let cases = [
        (include_bytes!("testdata/attached-characteristics-sources-leave-original.mtg").as_slice(), include_str!("testdata/attached-characteristics-sources-leave-original.check")),
        (include_bytes!("testdata/attached-characteristic-overrides-compose-original.mtg").as_slice(), include_str!("testdata/attached-characteristic-overrides-compose-original.check")),
        (include_bytes!("testdata/attached-characteristic-overrides-reenter-original.mtg").as_slice(), include_str!("testdata/attached-characteristic-overrides-reenter-original.check")),
        (include_bytes!("testdata/attached-tap-life-loss-source-departure-original.mtg").as_slice(), include_str!("testdata/attached-tap-life-loss-source-departure-original.check")),
        (include_bytes!("testdata/attached-land-animation-typed-original.mtg").as_slice(), include_str!("testdata/attached-land-animation-typed-original.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-flying-rejects-ground-block.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-flying-rejects-ground-block.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-delayed-exile-return.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-delayed-exile-return.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-delayed-exile-illegal-aura.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-delayed-exile-illegal-aura.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-cost.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-cost.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-expires.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-expires.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-rejects-buried.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-rejects-buried.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-rejects-foreign.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/top-graveyard-exile-rejects-foreign.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-sacrifice-return.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-sacrifice-return.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-land-animation-and-recovery.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-land-animation-and-recovery.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-land-recovery-declined.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-land-recovery-declined.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-land-animation-expires.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-land-animation-expires.check")),
        (include_bytes!("testdata/attached-named-mana-rejects-original-ability-original.mtg").as_slice(), include_str!("testdata/attached-named-mana-rejects-original-ability-original.check")),
        (include_bytes!("testdata/attached-subtype-keywords-change-original.mtg").as_slice(), include_str!("testdata/attached-subtype-keywords-change-original.check")),
    ];
    let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, check) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, "attached-aura-review", path);
            let output = String::from_utf8_lossy(&result.output);
            let expected_code = u8::from(check.trim_start().starts_with("illegal"));
            assert_eq!(result.code, expected_code, "{path:?}: {output}");
            for expected in check
                .lines()
                .filter(|line| !line.is_empty() && *line != "illegal;")
            {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(&output, expected),
                    "{path:?}: missing {expected}: {output}"
                );
            }
        }
    }
}

#[test]
fn aura_self_reattachment_preserves_the_original_damage_trigger() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "attached-creature-damage-self-reattach-original",
        include_bytes!("testdata/attached-creature-damage-self-reattach-original.mtg"),
        include_str!("testdata/attached-creature-damage-self-reattach-original.check"),
    )]);
}

#[test]
fn attached_named_mana_rejection_keeps_the_exact_payment_reason() {
    let source = include_bytes!(
        "../../../compliance/cases/foundation/05-effects/attached-named-mana-rejects-original-ability.mtg"
    )
    .as_slice();
    let mut execute = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    for (path, reason) in [
        (crate::ExecutionPath::Native, "cannot_pay"),
        (
            crate::ExecutionPath::PlayerView,
            "PlayerView action binding: InvalidAction; intent=Some(CastSpell",
        ),
    ] {
        let result = execute(source, "attached-named-mana-rejection", path);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 1, "{path:?}: {output}");
        assert!(
            output.starts_with(reason),
            "{path:?}: expected {reason}, got {output}"
        );
    }
}
