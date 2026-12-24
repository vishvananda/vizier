#[test]
fn remove_all_counters_and_zero_case_agree_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "remove two counter kinds",
            include_bytes!("testdata/generic-node-remove-all-counters.mtg"),
            include_str!("testdata/generic-node-remove-all-counters.check"),
        ),
        (
            "zero counters continues",
            include_bytes!("testdata/generic-node-remove-all-counters-zero.mtg"),
            include_str!("testdata/generic-node-remove-all-counters-zero.check"),
        ),
    ]);
}
