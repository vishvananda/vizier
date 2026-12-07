//! Preserve the granted haste and next-end-step-exile copy exception.

#[test]
fn hypothetical_copy_chain_keeps_copiable_haste_exception() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "activated-copy-token-controller-migration-original",
        include_bytes!("testdata/activated-copy-token-controller-migration-original.mtg")
            .as_slice(),
        include_str!("testdata/activated-copy-token-controller-migration-original.check"),
    )]);
}
