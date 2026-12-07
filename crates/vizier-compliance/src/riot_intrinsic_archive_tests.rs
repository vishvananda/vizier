//! Preserve the original intrinsic repeated Riot cases independently of grants.

#[test]
fn intrinsic_repeated_riot_agrees_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "private.riot.intrinsic_counters",
            include_bytes!("testdata/riot-intrinsic-repeated-counters-original.mtg").as_slice(),
            include_str!("testdata/riot-intrinsic-repeated-counters-original.check"),
        ),
        (
            "private.riot.intrinsic_counters_no_haste",
            include_bytes!("testdata/riot-intrinsic-repeated-counters-no-haste-original.mtg")
                .as_slice(),
            include_str!("testdata/riot-intrinsic-repeated-counters-no-haste-original.check"),
        ),
        (
            "private.riot.intrinsic_mixed",
            include_bytes!("testdata/riot-intrinsic-repeated-mixed-original.mtg").as_slice(),
            include_str!("testdata/riot-intrinsic-repeated-mixed-original.check"),
        ),
    ]);
}
