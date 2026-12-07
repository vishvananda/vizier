//! Preserve the synthetic counter-removal ability needed to test kicked Fear
//! after its entry counters are gone. The admitted Duskwalker prints Kicker,
//! two +1/+1 counters, and Fear, but no counter-removal ability. Fate Transfer
//! would move all counters off Duskwalker, but its face 0, ability 0 is not
//! supported in the pinned Oracle Grammar data.

#[test]
fn kicked_fear_after_counter_removal_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.kicked-entry.fear-without-counters",
        include_bytes!("testdata/foundation-kicked-entry-original/fear-without-counters.mtg"),
        include_str!("testdata/foundation-kicked-entry-original/fear-without-counters.check"),
    )]);
}
