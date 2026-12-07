//! Intimidate's positive and negative cases share the native and recipient boundaries.

#[test]
fn foundation_cases_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/03-combat/intimidate-allows-colored-artifact", 0),
        (
            "foundation/03-combat/intimidate-allows-colorless-artifact",
            0,
        ),
        ("foundation/03-combat/intimidate-allows-shared-color", 0),
        (
            "foundation/03-combat/intimidate-colorless-allows-artifact",
            0,
        ),
        (
            "foundation/03-combat/intimidate-colorless-rejects-colored",
            1,
        ),
        (
            "foundation/03-combat/intimidate-colorless-rejects-colorless",
            1,
        ),
        (
            "foundation/03-combat/intimidate-multicolor-shares-any-color",
            0,
        ),
        (
            "foundation/03-combat/intimidate-near-miss-without-keyword",
            0,
        ),
        ("foundation/03-combat/intimidate-rejects-different-color", 1),
    ]);
}
