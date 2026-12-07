//! Paired target-filtering regressions behind the retained test entry.
use super::*;

pub(super) fn assertions() {
    crate::bolster_suspend_packet_tests::positive_and_negative_foundations_agree_with_recipient();
    crate::hybrid_card_packet_tests::golgari_return_requires_own_graveyard_creature_and_legal_sacrifice();
    crate::hybrid_card_packet_tests::canonical_hybrid_cases_match_expectations_through_both_recipients();
    crate::haste_hexproof_packet_tests::hexproof_allows_own_targets_and_refuses_opposing_spells_and_abilities();

    crate::modular_foundation_tests::exemplars_agree_through_player_view();
    for case in [
        "fixed-target-return-owner-hand",
        "fixed-target-return-owner-hand-partial",
        "effect-then-controller-draw-all-targets-illegal",
        "unblockable-draw-illegal-target",
    ] {
        compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
}
