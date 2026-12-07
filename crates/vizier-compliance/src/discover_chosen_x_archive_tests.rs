//! Preserve the original direct Discover X spell and its private threshold.

#[test]
fn hypothetical_discover_spell_uses_its_own_variable_cost_x() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "discover-chosen-x-original",
        include_bytes!("testdata/discover-chosen-x-original.mtg").as_slice(),
        include_str!("testdata/discover-chosen-x-original.check"),
    )]);
}
