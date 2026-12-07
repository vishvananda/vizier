//! Preserve the original same-object duplicate keyword programs in paired tests.

#[test]
fn duplicate_combat_keyword_instances_remain_pairwise_covered() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "dethrone-multiple-instances-original",
            include_bytes!("testdata/dethrone-multiple-instances-original.mtg").as_slice(),
            include_str!("testdata/dethrone-multiple-instances-original.check"),
        ),
        (
            "flanking-multiple-instances-original",
            include_bytes!("testdata/flanking-multiple-instances-original.mtg").as_slice(),
            include_str!("testdata/flanking-multiple-instances-original.check"),
        ),
        (
            "training-multiple-instances-original",
            include_bytes!("testdata/training-multiple-instances-original.mtg").as_slice(),
            include_str!("testdata/training-multiple-instances-original.check"),
        ),
    ]);
}
