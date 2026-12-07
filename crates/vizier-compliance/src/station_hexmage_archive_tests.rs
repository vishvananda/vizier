//! Preserve the original one-counter loss and same-incarnation undefined-power probes.
#[test]
fn station_exact_originals_survive_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "station-threshold-loss-original",
            include_bytes!("testdata/station-hexmage-archive/station-threshold-loss-original.mtg")
                .as_slice(),
            include_str!("testdata/station-hexmage-archive/station-threshold-loss-original.check"),
        ),
        (
            "station-undefined-power-original",
            include_bytes!("testdata/station-hexmage-archive/station-undefined-power-original.mtg")
                .as_slice(),
            include_str!("testdata/station-hexmage-archive/station-undefined-power-original.check"),
        ),
    ]);
}
