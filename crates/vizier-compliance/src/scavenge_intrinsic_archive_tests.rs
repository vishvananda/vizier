//! Preserve the original intrinsic Scavenge {0} numeric proofs separately from Varolz's grant.
#[test]
fn original_intrinsic_scavenge_numeric_cases_agree_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "private.scavenge.last_known_power_original",
            include_bytes!("testdata/scavenge-last-known-power-original.mtg").as_slice(),
            include_str!("testdata/scavenge-last-known-power-original.check"),
        ),
        (
            "private.scavenge.negative_power_original",
            include_bytes!("testdata/scavenge-negative-power-original.mtg").as_slice(),
            include_str!("testdata/scavenge-negative-power-original.check"),
        ),
        (
            "private.scavenge.zero_power_original",
            include_bytes!("testdata/scavenge-zero-power-original.mtg").as_slice(),
            include_str!("testdata/scavenge-zero-power-original.check"),
        ),
    ]);
}
