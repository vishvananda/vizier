//! Preserve exact hypothetical Craft tribal material rules.

#[test]
fn tribal_slots_require_distinct_materials_in_both_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "craft-tribal-materials-original",
            include_bytes!("testdata/craft-tribal-materials-original.mtg").as_slice(),
            include_str!("testdata/craft-tribal-materials-original.check"),
        ),
        (
            "craft-tribal-missing-slot-original",
            include_bytes!("testdata/craft-tribal-missing-slot-original.mtg").as_slice(),
            include_str!("testdata/craft-tribal-missing-slot-original.check"),
        ),
    ]);
}
