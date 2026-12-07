//! Retain intrinsic Rebound-X coverage alongside the printed grant cases.

#[test]
fn intrinsic_rebound_x_keeps_its_original_target_and_cast_elections() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "rebound-free-x-original",
            include_bytes!("testdata/rebound-free-x-original.mtg").as_slice(),
            include_str!("testdata/rebound-free-x-original.check"),
        ),
        (
            "rebound-free-x-near-miss-original",
            include_bytes!("testdata/rebound-free-x-near-miss-original.mtg").as_slice(),
            include_str!("testdata/rebound-free-x-near-miss-original.check"),
        ),
        (
            "rebound-free-x-untargeted-original",
            include_bytes!("testdata/rebound-free-x-untargeted-original.mtg").as_slice(),
            include_str!("testdata/rebound-free-x-untargeted-original.check"),
        ),
    ]);
}
