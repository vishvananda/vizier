//! Retain the exact one-counter payment with a subsequent life-gain effect.
#[test]
fn original_saga_lore_payment_does_not_trigger_a_chapter() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "saga-lore-removal-exact-original",
        include_bytes!("testdata/saga-counter-removal-original.mtg").as_slice(),
        include_str!("testdata/saga-counter-removal-original.check"),
    )]);
}
