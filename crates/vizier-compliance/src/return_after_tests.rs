//! Existing temporary-exile scripts agree through both execution boundaries.
#[test]
fn source_bounded_exile_cases_agree_through_both_adapters() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        (
            "foundation/temporary-exile/source-left-before-resolution",
            0,
        ),
        ("foundation/temporary-exile/return-owner", 0),
        ("foundation/temporary-exile/other-source-left", 0),
        ("foundation/temporary-exile/nonland-types", 0),
        ("foundation/temporary-exile/new-source-incarnation", 0),
        ("foundation/temporary-exile/land-near-miss", 1),
        ("foundation/temporary-exile/land-near-miss-valid-control", 0),
        ("foundation/temporary-exile/controller-near-miss", 1),
        (
            "foundation/temporary-exile/controller-near-miss-valid-control",
            0,
        ),
        ("foundation/temporary-exile/controller-revalidated", 0),
        ("sets/M14/banisher-priest", 0),
        ("sets/JOU/banishing-light", 0),
    ]);
}
