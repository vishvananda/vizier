//! Reuse the published exert cases at both recipient boundaries.
#[test]
fn exert_activation_cost_preserves_published_paired_cases() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "activation untaps two lands",
            include_bytes!("../../../compliance/cases/foundation/exert-activation-cost.mtg"),
            include_str!("../../../compliance/cases/foundation/exert-activation-cost.check"),
        ),
        (
            "exert damage and next untap",
            include_bytes!("../../../compliance/cases/sets/HOU/fervent-paincaster.mtg"),
            include_str!("../../../compliance/cases/sets/HOU/fervent-paincaster.check"),
        ),
        (
            "repeated exert and effect untaps",
            include_bytes!("../../../compliance/cases/foundation/exert-untap-and-repeat.mtg"),
            include_str!("../../../compliance/cases/foundation/exert-untap-and-repeat.check"),
        ),
    ]);
}
