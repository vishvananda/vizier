#[test]
fn life_gain_total_agrees_across_recipient_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "life gain total",
        include_bytes!("testdata/generic-life-gain-total.mtg"),
        include_str!("testdata/generic-life-gain-total.check"),
    )]);
}
