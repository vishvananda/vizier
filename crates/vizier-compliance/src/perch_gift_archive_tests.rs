//! Preserve the exact unprinted Gift turn/life/graveyard probe.
#[test]
fn gift_extra_turn_original_survives_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "gift-extra-turn-original",
        include_bytes!("testdata/perch-archive/gift-extra-turn-original.mtg").as_slice(),
        include_str!("testdata/perch-archive/gift-extra-turn-original.check"),
    )]);
}
