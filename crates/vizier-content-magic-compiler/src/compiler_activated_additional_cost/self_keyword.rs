#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};

    pub(crate) fn parses_temporary_self_keyword_grant_with_a_permanent_sacrifice_cost() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{1}, Sacrifice a permanent: This creature gains flying until end of turn.",
            "Creature",
        );
        let AbilityAst::ActivatedEffects {
            additional_costs,
            effects,
            duration,
            ..
        } = &card.abilities[0].ast
        else {
            panic!("activated ability");
        };
        assert!(matches!(
            additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                controller: crate::TargetSpecControllerRelation::SourceController,
                owner: crate::TargetSpecOwnerRelation::Any,
                ..
            })] if required_types.is_empty()
        ));
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Flying,
                recipient: EffectRecipient::Source,
            }]
        );
    }
}
