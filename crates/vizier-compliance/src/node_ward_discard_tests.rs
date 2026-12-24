#[test]
fn ward_discard_payment_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "payer discards a card",
            include_bytes!("testdata/generic-node-ward-discard-paid.mtg"),
            include_str!("testdata/generic-node-ward-discard-paid.check"),
        ),
        (
            "empty hand cannot pay",
            include_bytes!("testdata/generic-node-ward-discard-empty.mtg"),
            include_str!("testdata/generic-node-ward-discard-empty.check"),
        ),
    ]);
}
