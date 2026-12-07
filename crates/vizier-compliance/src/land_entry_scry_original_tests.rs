//! Preserve the unprinted land-entry scry amounts alongside printed triggers.

#[test]
fn original_land_scry_order_and_short_library_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "land entry scry two reorder",
            include_bytes!("testdata/land-entry-scry-original/land-entry-scry-two-reorder.mtg"),
            include_str!("testdata/land-entry-scry-original/land-entry-scry-two-reorder.check"),
        ),
        (
            "land entry scry three with two cards",
            include_bytes!(
                "testdata/land-entry-scry-original/land-entry-scry-three-short-library.mtg"
            ),
            include_str!(
                "testdata/land-entry-scry-original/land-entry-scry-three-short-library.check"
            ),
        ),
    ]);
}
