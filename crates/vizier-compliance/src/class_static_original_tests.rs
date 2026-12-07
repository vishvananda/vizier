//! Preserve the unprinted additive static Class thresholds beside printed cases.

#[test]
fn original_additive_class_static_thresholds_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "original Class level one",
            include_bytes!("testdata/class-static-original/class-static-level-one.mtg"),
            include_str!("testdata/class-static-original/class-static-level-one.check"),
        ),
        (
            "original Class level three",
            include_bytes!("testdata/class-static-original/class-static-level-three.mtg"),
            include_str!("testdata/class-static-original/class-static-level-three.check"),
        ),
    ]);
}
