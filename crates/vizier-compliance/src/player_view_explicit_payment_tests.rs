//! A later fixture action must not depend on an unspecified auto-payment choice.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn mirrodins_core_reserves_its_charged_source_for_colored_mana() {
    compare_cases(&[("sets/DST/mirrodin-s-core", 0)]);
    crate::player_view_saddle_tests::saddle_payments_designation_and_attack_agree_through_player_view();
}

#[test]
fn pause_for_reflection_convokes_helpers_and_preserves_the_pinger() {
    crate::entry_token_packet_tests::mana_helpers_and_required_attack_obey_restrictions();
    crate::team_pump_packet_tests::convoke_taps_five_helpers_including_one_for_green_and_cannot_reuse_them();
    crate::team_pump_packet_tests::affinity_counts_only_controlled_matching_permanents_and_preserves_white();

    crate::player_view_improvise_foundation_tests::roots::initial_payment_stack_and_resolution_roundtrip_for_both_recipients();
    crate::player_view_soulbond_tests::roots::assert_roots(&[0, 1, 2, 9, 10, 15]);
    compare_cases(&[("sets/GRN/pause-for-reflection", 0)]);
}

#[test]
fn astrolabe_uses_the_snow_land_and_keeps_all_five_color_proofs() {
    crate::player_view_soulbond_tests::roots::assert_roots(&[4, 5]);
    compare_cases(&[("sets/MH1/arcum-s-astrolabe", 0)]);
}

#[test]
fn ramosian_greatsword_explicit_payment_agrees_through_player_view() {
    crate::player_view_soulbond_tests::assert_copy_cases();
    compare_cases(&[("sets/MOM/ramosian-greatsword", 0)]);
    crate::player_view_saddle_tests::gilded_ghoda_oracle_behavior_agrees_through_player_view();
}

#[test]
fn quinjet_mana_and_crew_agree_through_player_view() {
    compare_cases(&[("sets/MSH/dependable-quinjet", 0)]);
    crate::player_view_saddle_tests::roots::saddle_retained_payment_and_resolved_designation_roundtrip_for_both_recipients();
}

#[test]
fn treasure_return_cost_accepts_two_and_rejects_incomplete_or_foreign_picks() {
    crate::player_view_improvise_foundation_tests::improvise_foundations_and_exemplars_agree_through_player_view();
    crate::player_view_soulbond_tests::assert_exemplar_case();
    compare_cases(&[
        ("foundation/05-effects/treasure-paid-graveyard-return", 0),
        (
            "foundation/05-effects/treasure-paid-graveyard-return-rejects-one",
            1,
        ),
        (
            "foundation/05-effects/treasure-paid-graveyard-return-rejects-nontreasure",
            1,
        ),
        (
            "foundation/05-effects/treasure-paid-graveyard-return-rejects-other-controller",
            1,
        ),
        (
            "foundation/05-effects/treasure-paid-graveyard-return-rejects-battlefield",
            1,
        ),
    ]);
}
