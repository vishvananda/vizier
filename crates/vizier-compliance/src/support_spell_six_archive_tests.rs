//! An unprinted spell with support six retains its exact six-target proof.

#[test]
fn hypothetical_support_six_spell_keeps_all_six_targets() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "support-spell-six-migration-original",
        include_bytes!("testdata/support-spell-six-migration-original.mtg").as_slice(),
        include_str!("testdata/support-spell-six-migration-original.check"),
    )]);
}
