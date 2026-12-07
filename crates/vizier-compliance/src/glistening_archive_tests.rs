//! Keep the exact literal twice and zero Incubate programs as paired tests.
#[test]
fn original_literal_incubate_programs_remain_paired() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "incubate-original-twice",
            include_bytes!("testdata/incubate-twice-original.mtg").as_slice(),
            include_str!("testdata/incubate-twice-original.check"),
        ),
        (
            "incubate-original-zero",
            include_bytes!("testdata/incubate-zero-original.mtg").as_slice(),
            include_str!("testdata/incubate-zero-original.check"),
        ),
    ]);
}
