//! Sneak proof fixtures cover native execution, wire views and independent roots.
pub(crate) fn assert_sneak_cases() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/sneak-creature-hybrid", 0),
        ("foundation/02-casting/sneak-returns-to-owner", 0),
        ("foundation/02-casting/sneak-sorcery", 0),
        ("foundation/02-casting/sneak-instant", 0),
        ("foundation/02-casting/sneak-normal-cast", 0),
        ("foundation/02-casting/sneak-blocked", 1),
        ("foundation/02-casting/sneak-before-blockers", 1),
        ("foundation/02-casting/sneak-after-damage", 1),
        ("foundation/02-casting/sneak-wrong-color", 1),
        ("foundation/02-casting/sneak-without-keyword", 1),
    ]);
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "sneak-variable",
            include_bytes!("testdata/sneak-variable.mtg"),
            include_str!("testdata/sneak-variable.check"),
        ),
        (
            "sneak-noncreature",
            include_bytes!("testdata/sneak-noncreature.mtg"),
            include_str!("testdata/sneak-noncreature.check"),
        ),
    ]);
}

#[test]
fn hypothetical_sneak_cost_and_type_remain_exact_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "sneak-variable",
            include_bytes!("testdata/sneak-variable.mtg"),
            include_str!("testdata/sneak-variable.check"),
        ),
        (
            "sneak-noncreature",
            include_bytes!("testdata/sneak-noncreature.mtg"),
            include_str!("testdata/sneak-noncreature.check"),
        ),
    ]);
}
