#[test]
fn printed_activation_observer_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "the opponent activates a nonmana ability",
            include_bytes!("testdata/node-activation-observer-opponent.mtg"),
            include_str!("testdata/node-activation-observer-opponent.check"),
        ),
        (
            "the observer's controller differs from the activator",
            include_bytes!("testdata/node-activation-observer-recipient.mtg"),
            include_str!("testdata/node-activation-observer-recipient.check"),
        ),
        (
            "mana is ignored and the controller's activation is observed",
            include_bytes!("testdata/node-activation-observer-controller.mtg"),
            include_str!("testdata/node-activation-observer-controller.check"),
        ),
    ]);
}
