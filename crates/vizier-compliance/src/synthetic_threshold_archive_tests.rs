//! Exact hypothetical rules-text probes retained outside the portable corpus.

#[test]
fn legacy_initiative_entry_phrasing() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "initiative-battlefield-entry-migration-original",
            include_bytes!("testdata/initiative-battlefield-entry-migration-original.mtg")
                .as_slice(),
            include_str!("testdata/initiative-battlefield-entry-migration-original.check"),
        ),
        (
            "initiative-named-entry-migration-original",
            include_bytes!("testdata/initiative-named-entry-migration-original.mtg").as_slice(),
            include_str!("testdata/initiative-named-entry-migration-original.check"),
        ),
    ]);
}

#[test]
fn hypothetical_double_graveyard_discount_respects_the_color_floor() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "scaled-discount-migration-original",
            include_bytes!("testdata/scaled-discount-migration-original.mtg").as_slice(),
            include_str!("testdata/scaled-discount-migration-original.check"),
        ),
        (
            "colored-floor-migration-original",
            include_bytes!("testdata/colored-floor-migration-original.mtg").as_slice(),
            include_str!("testdata/colored-floor-migration-original.check"),
        ),
    ]);
}

#[test]
fn hypothetical_incubator_uses_its_controller_not_its_owner() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "incubate-activated-migration-original",
        include_bytes!("testdata/incubate-activated-migration-original.mtg").as_slice(),
        include_str!("testdata/incubate-activated-migration-original.check"),
    )]);
}
