//! Shared continuations must agree through both issued command boundaries.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn counter_then_draw_keeps_resolution_payment_independent_of_hidden_draws() {
    crate::temporary_control_foundation_tests::temporary_control_expiry_and_invalid_targets_agree_through_player_view();
    crate::temporary_control_root_tests::borrowed_haste_expires_at_cleanup();
    compare_cases(&[
        ("foundation/06-stack/counter-draw-payment-sequence", 0),
        ("sets/GPT/runeboggle", 0),
    ]);
}

#[test]
fn destruction_then_scry_exports_the_current_inspection_window() {
    crate::corpus_snow_ward_packet_tests::screen_target_domain_ward_payment_and_departure_are_exact(
    );
    crate::corpus_permanent_packet_review_tests::prison_realm_observes_exile_scry_and_target_restrictions();
    crate::temporary_control_foundation_tests::temporary_control_scry_continuation_agrees_through_player_view();
    crate::temporary_control_root_tests::scry_after_control_and_untap_rebuilds_both_recipient_roots(
    );
    compare_cases(&[("sets/CLB/guiding-bolt", 0)]);
}

#[test]
fn optional_tap_then_draw_exports_each_scalar_branch() {
    crate::temporary_control_foundation_tests::temporary_control_attack_and_tap_agree_through_player_view();
    crate::temporary_control_foundation_tests::temporary_control_exemplars_agree_through_player_view();
    compare_cases(&[("sets/TMP/twitch", 0)]);
}
