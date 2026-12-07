pub(crate) fn activated(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![crate::EffectSpec::ResourceSequence(
                crate::ResourceSequenceKind::CoordinatedTapAndLandDestruction,
            )],
            duration: None,
        },
        "activated.coordinated_land_selection",
        "choice.tap_white_creatures_choose_plains_destroy_unchosen",
    )
}
