//! Preserve the unprinted modal Gift announcement and delivery exactly.

#[test]
fn hypothetical_modal_gift_keeps_choice_and_delivery() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "gift-modal-migration-original",
        include_bytes!("testdata/gift-modal-migration-original.mtg").as_slice(),
        include_str!("testdata/gift-modal-migration-original.check"),
    )]);
}

#[test]
fn hypothetical_instant_gifts_an_octopus_before_its_own_effect() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "gift-octopus-original",
        include_bytes!("testdata/gift-octopus-original.mtg"),
        include_str!("testdata/gift-octopus-original.check"),
    )]);
}
