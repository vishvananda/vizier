#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

    pub(crate) fn activated_trample_grant_is_a_temporary_source_keyword() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{R}: This creature gains trample until end of turn.",
            "Creature",
        );

        let AbilityAst::ActivatedEffects {
            effects, duration, ..
        } = &card.abilities[0].ast
        else {
            panic!("activated effects");
        };
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Trample,
                recipient: EffectRecipient::Source,
            }]
        );
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
    }
}
