//! Exact hypothetical subjects retained beside their printed witnesses.

#[test]
fn original_artifact_and_conditional_aura_cases_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "artifact creature gains power and toughness per artifact",
            include_bytes!("testdata/artifact-aura-original/artifact-count-artifact-subject.mtg"),
            include_str!("testdata/artifact-aura-original/artifact-count-artifact-subject.check"),
        ),
        (
            "both conditional keywords end with blue support",
            include_bytes!("testdata/artifact-aura-original/attached-color-or-keywords-end.mtg"),
            include_str!("testdata/artifact-aura-original/attached-color-or-keywords-end.check"),
        ),
        (
            "blue support grants both conditional keywords",
            include_bytes!(
                "testdata/artifact-aura-original/attached-color-or-keywords-second-color.mtg"
            ),
            include_str!(
                "testdata/artifact-aura-original/attached-color-or-keywords-second-color.check"
            ),
        ),
    ]);
}
