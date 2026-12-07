//! Keep the original single mana ability that spends both counters together.
#[test]
fn original_amass_counter_tax_keeps_the_zero_toughness_army() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original amass restores zero-toughness Army during payment",
        include_bytes!("testdata/amass-after-counter-cost-payment-original.mtg").as_slice(),
        include_str!("testdata/amass-after-counter-cost-payment-original.check"),
    )]);
}
