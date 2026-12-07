//! Exact synthetic numeric and selector shapes absent from the pinned Oracle
//! corpus. The pinned 2026-11-26 Oracle Grammar snapshot has no Dredge 0 card,
//! no noncreature Sliver permanent, and no card combining minimum-three with
//! maximum-one blocking. Their original inputs remain paired through both
//! roots. Existing printed controls remain in the public corpus: Dredge 1/2/3/6,
//! Enduring Sliver's grant to creature Slivers, and Rampaging Ceratops.

#[test]
pub(crate) fn zero_dredge_replacement_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.dredge.number_0-original",
        include_bytes!("testdata/foundation-numeric-unprinted-original/dredge-number-0.mtg"),
        include_str!("testdata/foundation-numeric-unprinted-original/dredge-number-0.check"),
    )]);
}

#[test]
fn outlast_grant_to_noncreature_sliver_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.outlast.grant_noncreature-original",
        include_bytes!(
            "testdata/foundation-numeric-unprinted-original/outlast-grant-noncreature.mtg"
        ),
        include_str!(
            "testdata/foundation-numeric-unprinted-original/outlast-grant-noncreature.check"
        ),
    )]);
}

#[test]
fn conflicting_minimum_and_maximum_blocking_remains_an_exact_private_case() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "foundation.minimum-three-blockers.conflicting-maximum-original",
        include_bytes!("testdata/foundation-numeric-unprinted-original/conflicting-maximum.mtg"),
        include_str!("testdata/foundation-numeric-unprinted-original/conflicting-maximum.check"),
    )]);
}
