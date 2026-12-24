#[test]
fn source_targeting_agrees_across_native_and_recipient_roots() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "spells and an activated ability target the source",
            include_bytes!("testdata/generic-source-targeting-positive.mtg"),
            include_str!("testdata/generic-source-targeting-positive.check"),
        ),
        (
            "an opponent's spell and ability target the source",
            include_bytes!("testdata/generic-source-targeting-opponent.mtg"),
            include_str!("testdata/generic-source-targeting-opponent.check"),
        ),
        (
            "targeting another creature does not trigger the source",
            include_bytes!("testdata/generic-source-targeting-negative.mtg"),
            include_str!("testdata/generic-source-targeting-negative.check"),
        ),
    ]);
}
