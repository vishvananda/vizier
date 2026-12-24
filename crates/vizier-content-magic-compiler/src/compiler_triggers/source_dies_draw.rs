#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn assert_source_death_draw_contract() {
        use crate::AbilityAst;

        super::artifact_tests::artifact_death_draw_compiles_renders_and_roundtrips();
        super::aura_attached_tests::attached_creature_death_draw_renders_dies();
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "When this creature dies, draw a card.",
            "Creature — Human",
        );
        let ability = &card.abilities[0];
        // The trigger lowers through nodes: the controller draws one card.
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        assert!(
            matches!(&ability.ast, AbilityAst::TriggeredEffects { trigger, .. }
            if trigger.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.to_zone == Some(crate::AbilityZone::Graveyard))
        );
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(ability),
            [
                crate::compiler_drk_capability_tests::Step::Int(1),
                crate::compiler_drk_capability_tests::Step::Event(vizier_rules::ProposalKind::Draw),
            ]
        );
    }
}

#[cfg(test)]
mod artifact_tests;
#[cfg(test)]
#[path = "source_dies_draw/aura_attached_tests.rs"]
mod aura_attached_tests;
