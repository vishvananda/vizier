#[test]
fn source_counter_payment_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "paid",
            include_bytes!("testdata/generic-source-counter-payment-paid.mtg"),
            include_str!("testdata/generic-source-counter-payment-paid.check"),
        ),
        (
            "declined",
            include_bytes!("testdata/generic-source-counter-payment-declined.mtg"),
            include_str!("testdata/generic-source-counter-payment-declined.check"),
        ),
        (
            "insufficient",
            include_bytes!("testdata/generic-source-counter-payment-short.mtg"),
            include_str!("testdata/generic-source-counter-payment-short.check"),
        ),
        (
            "source leaves before payment",
            include_bytes!("testdata/generic-source-counter-payment-source-gone.mtg"),
            include_str!("testdata/generic-source-counter-payment-source-gone.check"),
        ),
    ]);
}
