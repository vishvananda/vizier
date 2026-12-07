//! Exact original alternative-cost creature resolution and underpayment.
#[test]
fn hypothetical_variable_madness_creature_and_unpayable_x_remain_exact() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "madness-variable-original",
            include_bytes!("testdata/madness-variable-original/variable.mtg").as_slice(),
            include_str!("testdata/madness-variable-original/variable.check"),
        ),
        (
            "madness-variable-unpayable-original",
            include_bytes!("testdata/madness-variable-original/unpayable.mtg").as_slice(),
            include_str!("testdata/madness-variable-original/unpayable.check"),
        ),
    ]);
}
