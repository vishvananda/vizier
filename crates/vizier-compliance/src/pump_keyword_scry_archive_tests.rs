//! Preserve the exact hypothetical intrinsic keyword and damage filters.

#[test]
fn hypothetical_keyword_probes_survive_cleanup_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "pump-keyword-scry-expires-migration-original",
        include_bytes!("testdata/pump-keyword-scry-expires-migration-original.mtg").as_slice(),
        include_str!("testdata/pump-keyword-scry-expires-migration-original.check"),
    )]);
}
