use crate::ability_spec::activated_effects;
use crate::{AbilityAst, EffectSpec, TargetSpecPredicate};

pub(crate) fn word_replacement_and_upkeep(
    activation: crate::ActivationSpec,
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::WhiteEnchantmentWithoutCumulativeUpkeep,
            )],
            vec![
                EffectSpec::ChangeTextWords(crate::TextWordDomain::Color),
                EffectSpec::GiveAbility {
                    recipient: crate::EffectRecipient::Target,
                    granted: Box::new(granted),
                    granted_ability_ordinal: 0,
                    granted_syntax,
                    granted_mechanic,
                },
            ],
            None,
        ),
        "activated.change_text_and_grant_cumulative_upkeep",
        "continuous.text_word_substitution_and_grant_ability",
    )
}
