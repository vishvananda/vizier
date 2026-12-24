#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, ManaColor};

    pub(crate) fn tap_only_activation_adds_the_requested_amount_of_one_chosen_color() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "{T}: Add two mana of any one color.",
            "Artifact",
        );
        let AbilityAst::ActivatedEffects {
            activation,
            effects,
            ..
        } = &card.abilities[0].ast
        else {
            panic!("activated mana ability");
        };
        assert!(activation.mana_ability && activation.taps_source);
        // Node lowering holds the kinds in the activation and the amount in
        // the program: one validated resource action of two mana.
        let ability = &card.abilities[0];
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        assert_eq!(activation.mana_kind_choices, ManaColor::ALL);
        assert!(effects.is_empty());
        assert_eq!(
            crate::compiler_drk_capability_tests::steps(ability),
            [
                crate::compiler_drk_capability_tests::Step::Int(2),
                crate::compiler_drk_capability_tests::Step::Int(
                    vizier_rules::RESOURCE_VALIDATION_NONE
                ),
                crate::compiler_drk_capability_tests::Step::Action(
                    vizier_rules::ActionKind::AddValidatedResource
                ),
            ]
        );
    }
}
