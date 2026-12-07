//! Both recipients rebuild the live surveil suffix without repeating its prefix.
#[test]
fn committed_surveil_prefixes_agree_at_each_recipient_boundary() {
    for case in [
        "counter-then-surveil",
        "counter-then-surveil-invalid-target",
        "create-token-then-surveil",
        "temporary-global-modifier-then-surveil",
        "pump-surveil-expires",
        "pump-surveil-invalid-target",
    ] {
        super::support::compare(&format!(
            "compliance/cases/foundation/05-effects/{case}.mtg"
        ));
    }
    super::support::compare("compliance/cases/sets/GRN/unexplained-disappearance.mtg");
}

#[test]
fn unprinted_counter_and_surveil_two_keeps_original_ordering() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "unprinted counter followed by surveil two",
        include_bytes!("testdata/counter-then-surveil-original.mtg"),
        include_str!("testdata/counter-then-surveil-original.check"),
    )]);
}
