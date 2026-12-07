//! Preserve the exact unprinted self-triggering land entry draw proof.

#[test]
fn hypothetical_land_draws_on_its_own_entry() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "enters-draw-land-migration-original",
        include_bytes!("testdata/enters-draw-land-migration-original.mtg").as_slice(),
        include_str!("testdata/enters-draw-land-migration-original.check"),
    )]);
}
