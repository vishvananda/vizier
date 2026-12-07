pub(crate) fn choose_target_tap_state(
    predicate: crate::TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(predicate)],
            vec![EffectSpec::ChooseTappedState {
                recipient: EffectRecipient::Target,
            }],
            None,
        ),
        "spell.targeted_tap_state_choice",
        "permanent.choose_tapped_state",
    )
}

pub(crate) fn set_target_color(
    color: crate::ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::SpellOrPermanent,
            )],
            vec![EffectSpec::SetColor(color)],
            None,
        ),
        "spell.set_color",
        "continuous.set_color",
    )
}
