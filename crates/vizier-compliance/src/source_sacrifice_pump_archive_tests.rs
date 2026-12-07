//! Preserve the hypothetical tapped, mana-paid artifact's +2/+2 pump.

#[test]
fn artifact_self_sacrifice_pump_resolves_and_expires() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "source-sacrifice-target-pump-migration-original",
            include_bytes!("testdata/source-sacrifice-target-pump-migration-original.mtg")
                .as_slice(),
            include_str!("testdata/source-sacrifice-target-pump-migration-original.check"),
        ),
        (
            "source-sacrifice-target-pump-expires-at-cleanup-migration-original",
            include_bytes!(
                "testdata/source-sacrifice-target-pump-expires-at-cleanup-migration-original.mtg"
            )
            .as_slice(),
            include_str!(
                "testdata/source-sacrifice-target-pump-expires-at-cleanup-migration-original.check"
            ),
        ),
    ]);
}
