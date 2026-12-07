//! Preserve the original forms alongside the new printed compliance cards.

#[test]
fn free_station_draw_unlocks_only_after_its_two_charge_threshold() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "station-activated-striation-original",
            include_bytes!("testdata/station-activated-striation-original.mtg").as_slice(),
            include_str!("testdata/station-activated-striation-original.check"),
        ),
        (
            "station-activated-striation-unavailable-original",
            include_bytes!("testdata/station-activated-striation-unavailable-original.mtg")
                .as_slice(),
            include_str!("testdata/station-activated-striation-unavailable-original.check"),
        ),
    ]);
}

#[test]
fn instant_haunt_preserves_separate_enchantment_targets() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "haunt-instant-original",
        include_bytes!("testdata/haunt-instant-original.mtg").as_slice(),
        include_str!("testdata/haunt-instant-original.check"),
    )]);
}

#[test]
fn station_trigger_can_change_combat_damage_in_the_same_attack() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "station-triggered-striation-original",
        include_bytes!("testdata/station-triggered-striation-original.mtg").as_slice(),
        include_str!("testdata/station-triggered-striation-original.check"),
    )]);
}
