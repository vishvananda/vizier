//! Preserve exact numeric chosen-type effects that printed cards cannot express.

#[test]
fn asymmetric_bonus_uses_the_same_creature_selector() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "chosen-type-bonus-asymmetric-migration-original",
        include_bytes!("testdata/chosen-type-bonus-asymmetric-migration-original.mtg").as_slice(),
        include_str!("testdata/chosen-type-bonus-asymmetric-migration-original.check"),
    )]);
}

#[test]
fn plain_temporary_bonus_does_not_add_a_keyword() {
    // The pinned Oracle snapshot has no chosen-type temporary bonus with
    // this numeric-only shape. Printed cases cover Rally the Ranks without
    // indestructible and And They Shall Know No Fear with it.
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "chosen-type-bonus-temporary-plain-original",
        include_bytes!("testdata/chosen-type-bonus-temporary-plain-original.mtg"),
        include_str!("testdata/chosen-type-bonus-temporary-plain-original.check"),
    )]);
}
