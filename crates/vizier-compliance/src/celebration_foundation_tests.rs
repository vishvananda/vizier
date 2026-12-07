//! The same entry-history cases execute through native and issued recipient actions.
pub(crate) fn foundations_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/celebration/static-grants", 0),
        ("foundation/celebration/one-entry-land-near-miss", 0),
        ("foundation/celebration/entries-depart", 0),
        ("foundation/celebration/end-step", 0),
        ("foundation/celebration/end-step-near-miss", 0),
    ]);
}
