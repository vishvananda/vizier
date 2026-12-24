#[cfg(test)]
pub(crate) mod tests {
    use crate::GrantedKeyword;
    use crate::compiler_drk_capability_tests::{Step, steps};

    pub(crate) fn activated_trample_grant_is_a_temporary_source_keyword() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{R}: This creature gains trample until end of turn.",
            "Creature",
        );

        // Node lowering: one effect on the source that grants trample.
        let ability = &card.abilities[0];
        assert!(ability.spec.targets.is_empty());
        assert_eq!(ability.keywords, [GrantedKeyword::Trample]);
        assert_eq!(
            steps(ability).last(),
            Some(&Step::Action(
                vizier_rules::ActionKind::CreateContinuousEffect
            ))
        );
    }
}
