#[test]
fn source_counter_cost_matches_native_and_recipient_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "counter paid",
            include_bytes!("testdata/generic-source-counter-cost.mtg"),
            include_str!("testdata/generic-source-counter-cost.check"),
        ),
        (
            "tapped source cannot pay",
            include_bytes!("testdata/generic-source-counter-cost-tapped.mtg"),
            "illegal;\n",
        ),
        (
            "counter paid before untap",
            include_bytes!("testdata/generic-source-counter-untap.mtg"),
            include_str!("testdata/generic-source-counter-untap.check"),
        ),
    ]);
}
