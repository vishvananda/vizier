//! Separate the ordinary turn draw from the single granted entry trigger.
#[test]
fn max_speed_entry_trigger_draws_once_after_the_turn_draw() {
    crate::corpus_token_return_packet_tests::nesting_bot_starts_at_one_and_only_accelerates_once_per_own_turn();
    crate::corpus_token_return_packet_tests::canonical_token_cases_match_oracle_through_both_paths(
    );
    crate::corpus_speed_dredge_packet_tests::speed_graveyard_foundations_agree_through_recipient_actions();
    crate::corpus_speed_dredge_packet_tests::surveyor_agrees_through_recipient_actions();
    crate::corpus_speed_dredge_packet_tests::disguise_agrees_through_recipient_actions();
    crate::corpus_speed_dredge_packet_tests::discover_and_subtype_cards_agree_through_recipient_actions();
    crate::corpus_speed_dredge_packet_tests::dredge_cards_agree_through_recipient_actions();
    crate::corpus_speed_dredge_packet_tests::graveyard_self_grant_roots_roundtrip_before_and_after_activation();
    crate::corpus_speed_dredge_packet_tests::surveyor_payment_and_exiled_source_preserve_recipient_boundaries();
    let source = include_str!("testdata/max-speed-trigger-at-four-original.mtg");
    let before = source.replace("  A cast $subject;\n", "");
    assert_ne!(before, source);
    let mut session = crate::adapter::fixture_session();
    for (text, drawn) in [(before.as_str(), 1), (source, 2)] {
        let result = session(text.as_bytes(), "max-speed-entry");
        let output = String::from_utf8(result.output).unwrap();
        assert_eq!(result.code, 0, "{output}");
        assert!(
            output.contains(&format!("\nA.cards_drawn = {drawn};")),
            "{output}"
        );
    }
}

#[test]
fn unprinted_max_speed_entry_trigger_agrees_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "max-speed-entry-at-four",
            include_bytes!("testdata/max-speed-trigger-at-four-original.mtg"),
            include_str!("testdata/max-speed-trigger-at-four-original.check"),
        ),
        (
            "max-speed-entry-below-four",
            include_bytes!("testdata/max-speed-trigger-below-four-original.mtg"),
            include_str!("testdata/max-speed-trigger-below-four-original.check"),
        ),
    ]);
}

// No published speed reporter can watch life loss without starting engines.
#[test]
fn opponent_life_loss_without_engines_retains_zero_speed() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "speed-zero-without-engines-original",
        include_bytes!("testdata/speed-zero-without-engines-original.mtg").as_slice(),
        include_str!("testdata/speed-zero-without-engines-original.check"),
    )]);
}
