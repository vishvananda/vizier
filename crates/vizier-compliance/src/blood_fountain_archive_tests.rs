//! Retain the original non-sacrificing return ability and its exact targets.
#[test]
fn original_optional_graveyard_return() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "blood-fountain-original-optional-return",
        include_bytes!("testdata/blood-fountain-return-original.mtg").as_slice(),
        include_str!("testdata/blood-fountain-return-original.check"),
    )]);
}
