//! The original out-of-turn flash composition remains an exact private proof.

#[test]
fn flash_control_legend_choices_agree_through_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "out-of-turn flash control and simultaneous legend choices",
        include_bytes!("testdata/legend-simultaneous/flash-original.mtg"),
        include_str!("testdata/legend-simultaneous/flash-original.check"),
    )]);
}
