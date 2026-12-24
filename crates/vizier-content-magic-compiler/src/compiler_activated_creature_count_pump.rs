#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn controller_creature_count_pump_compiles() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{1}, {T}: Target creature gets +1/+1 until end of turn for each creature you control.",
            "Creature",
        );
        // Node lowering: the program counts the creatures as the effect
        // starts and captures the change.
        let ability = &card.abilities[0];
        assert_eq!(ability.syntax_form, "oracle.activated");
        assert!(ability.spec.activation.as_ref().unwrap().taps_source);
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
        );
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(ability),
            [crate::compiler_drk_capability_tests::Step::Action(
                vizier_rules::ActionKind::CreateContinuousEffect
            )]
        );
    }
}
