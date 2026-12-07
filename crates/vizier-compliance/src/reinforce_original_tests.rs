//! Preserve the hypothetical zero-mana Reinforce cost in its original scenario.

#[test]
fn zero_mana_reinforce_retains_original_facts_on_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "unprinted zero-mana Reinforce 2",
        include_bytes!("testdata/reinforce/zero-cost.mtg"),
        include_str!("testdata/reinforce/zero-cost.check"),
    )]);
}
