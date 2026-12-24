#[test]
fn tap_state_decision_survives_checkpoint_for_both_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "spell decline",
            include_bytes!("testdata/node-tap-state-decline.mtg"),
            include_str!("testdata/node-tap-state-decline.check"),
        ),
        (
            "spell tap",
            include_bytes!("testdata/node-tap-state-tap.mtg"),
            include_str!("testdata/node-tap-state-tap.check"),
        ),
        (
            "spell tap then untap",
            include_bytes!("testdata/node-tap-state-spell.mtg"),
            include_str!("testdata/node-tap-state-spell.check"),
        ),
        (
            "activated untap",
            include_bytes!("testdata/node-tap-state-ability.mtg"),
            include_str!("testdata/node-tap-state-ability.check"),
        ),
        (
            "trigger tap",
            include_bytes!("testdata/node-tap-state-trigger.mtg"),
            include_str!("testdata/node-tap-state-trigger.check"),
        ),
    ]);
}
