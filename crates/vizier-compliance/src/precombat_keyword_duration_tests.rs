//! Retain the hypothetical upkeep-to-end-of-combat keyword grant exactly.

#[test]
fn hypothetical_precombat_keyword_is_available_then_expires_on_both_boundaries() {
    use crate::player_view_retained_cost_tests::compare_private_cases;

    let expires =
        include_str!("testdata/precombat-end-of-combat-keyword-expires-after-combat-original.mtg");
    let final_action = "  B activate $after ability printed 1 targeting $target;\n}\n";
    let without_refused_action = format!(
        "{}}}\n",
        expires
            .strip_suffix(final_action)
            .expect("the final action tests the expired grant")
    );

    compare_private_cases(&[
        (
            "the upkeep grant supplies a legal precombat target",
            include_bytes!(
                "testdata/precombat-end-of-combat-keyword-applies-before-combat-original.mtg"
            ),
            include_str!(
                "testdata/precombat-end-of-combat-keyword-applies-before-combat-original.check"
            ),
        ),
        (
            "the same script reaches postcombat legally before the last action",
            without_refused_action.as_bytes(),
            concat!(
                "legal;\n",
                "turn.active_player = B;\n",
                "turn.phase = postcombat_main;\n",
                "$target.power = 0;\n",
                "$setter.tapped = true;\n",
                "$after.tapped = false;\n",
                "stack.objects = [];\n",
            ),
        ),
        (
            "only the postcombat flying-only action is illegal",
            expires.as_bytes(),
            include_str!(
                "testdata/precombat-end-of-combat-keyword-expires-after-combat-original.check"
            ),
        ),
    ]);
}
