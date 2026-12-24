#[test]
fn spell_caster_payment_agrees_across_recipients() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "caster pays",
            include_bytes!("testdata/generic-spell-caster-payment-paid.mtg"),
            include_str!("testdata/generic-spell-caster-payment-paid.check"),
        ),
        (
            "caster declines",
            include_bytes!("testdata/generic-spell-caster-payment-declined.mtg"),
            include_str!("testdata/generic-spell-caster-payment-declined.check"),
        ),
        (
            "caster cannot use observer mana",
            include_bytes!("testdata/generic-spell-caster-payment-short.mtg"),
            "illegal;\n",
        ),
    ]);
}
