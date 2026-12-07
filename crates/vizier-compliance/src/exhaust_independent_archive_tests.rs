//! Preserve the original two-object, two-ability counter exhaust proof.

#[test]
fn independent_exhaust_costs_are_per_ability_and_object() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "exhaust-independent-abilities-migration-original",
        include_bytes!("testdata/exhaust-independent-abilities-migration-original.mtg").as_slice(),
        include_str!("testdata/exhaust-independent-abilities-migration-original.check"),
    )]);
}
