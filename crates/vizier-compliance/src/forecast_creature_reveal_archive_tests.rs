//! Preserve Forecast's distinct printed “reveal this creature” presentation.

#[test]
fn forecast_creature_wording_preserves_the_hand_activation() {
    let original = include_str!("testdata/forecast-creature-reveal-migration-original.mtg");
    assert!(original.contains("Reveal this creature from your hand"));
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "forecast-creature-reveal-migration-original-expanded",
        include_bytes!("testdata/forecast-creature-reveal-migration-original.mtg").as_slice(),
        include_str!("testdata/forecast-creature-reveal-migration-original-expanded.check"),
    )]);
}
