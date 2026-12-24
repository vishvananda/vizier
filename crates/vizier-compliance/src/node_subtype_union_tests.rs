#[test]
fn subtype_union_contribution_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "both subtypes receive one contribution",
            include_bytes!("testdata/node-static-subtype-union-live.mtg"),
            include_str!("testdata/node-static-subtype-union-live.check"),
        ),
        (
            "removing the source removes the contribution",
            include_bytes!("testdata/node-static-subtype-union-departed.mtg"),
            include_str!("testdata/node-static-subtype-union-departed.check"),
        ),
    ]);
}
