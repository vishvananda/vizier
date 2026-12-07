//! The printed Faerie Vandal proves one +1/+1 counter on a second draw.
//! Preserve the original synthetic +1/+2 variant as exact private coverage.

#[test]
fn original_asymmetric_counter_remains_a_paired_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.effects.second_draw_counter_variant-original-plus-one-plus-two",
        include_bytes!("testdata/second-draw-counter-variant-original/original.mtg"),
        include_str!("testdata/second-draw-counter-variant-original/original.check"),
    )]);
}
