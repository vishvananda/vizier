fn target_keyword_grant(
    target: crate::TargetSpecPredicate,
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            vec![EffectSpec::GrantKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.target_grant_keyword",
        "continuous.grant_keyword_until_end_of_turn",
    )
}

fn controller_life_gain_spell(amount: NumberExpr) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount,
                recipient: EffectRecipient::AbilityController,
            })],
            None,
        ),
        "spell.controller_life_gain",
        "life.gain_controller",
    )
}
