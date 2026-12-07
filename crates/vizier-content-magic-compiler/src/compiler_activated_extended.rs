pub(crate) fn target_color_protection(
    activation: crate::ActivationSpec,
    subtype: String,
    color: crate::ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    let granted = crate::ability_spec::static_effect_ast(EffectSpec::StaticProtectionFromColor(
        vizier_content_magic::PermanentSetColor::Constant(color),
    ));
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentSubtype(subtype),
            )],
            vec![EffectSpec::GiveAbility {
                recipient: EffectRecipient::Target,
                granted: Box::new(granted),
                granted_ability_ordinal: 0,
                granted_syntax: "keyword.protection_from_color",
                granted_mechanic: "protection.from_color",
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_protection_until_end_of_turn",
        "continuous.target_grant_protection_until_end_of_turn",
    )
}

pub(crate) fn target_keyword_grant(
    activation: crate::ActivationSpec,
    target: TargetSpecPredicate,
    keyword: crate::GrantedKeyword,
    duration: EffectDuration,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            }],
            Some(duration),
        ),
        "activated.target_grant_keyword_eot",
        "continuous.grant_keyword_until_end_of_turn",
    )
}
