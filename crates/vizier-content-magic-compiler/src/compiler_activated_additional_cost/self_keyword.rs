#[cfg(test)]
pub(crate) mod tests {
    use crate::AbilityAst;

    pub(crate) fn parses_temporary_self_keyword_grant_with_a_permanent_sacrifice_cost() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{1}, Sacrifice a permanent: This creature gains flying until end of turn.",
            "Creature",
        );
        let AbilityAst::ActivatedEffects {
            additional_costs, ..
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
        // Node lowering: the program creates the continuous effect that
        // grants flying until end of turn.
        assert!(card.abilities[0].display.is_some());
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(&card.abilities[0]),
            [
                crate::compiler_drk_capability_tests::Step::Int(1),
                crate::compiler_drk_capability_tests::Step::Action(
                    vizier_rules::ActionKind::CreateContinuousEffect
                ),
            ]
        );
    }
}
