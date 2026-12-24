#[test]
fn turn_player_payment_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "opponent pays",
            include_bytes!("testdata/generic-turn-player-payment-paid.mtg"),
            include_str!("testdata/generic-turn-player-payment-paid.check"),
        ),
        (
            "opponent declines",
            include_bytes!("testdata/generic-turn-player-payment-declined.mtg"),
            include_str!("testdata/generic-turn-player-payment-declined.check"),
        ),
        (
            "opponent cannot use controller's mana",
            include_bytes!("testdata/generic-turn-player-payment-short.mtg"),
            include_str!("testdata/generic-turn-player-payment-short.check"),
        ),
    ]);
}
