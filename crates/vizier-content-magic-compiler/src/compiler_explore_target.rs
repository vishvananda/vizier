//! Targeted explore uses the same action as source explore, with normal target validation.
use crate::{AbilityAst, EffectSpec, TargetSpecPredicate};

pub(crate) fn targeted(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                    crate::PermanentType::Creature,
                ]),
            )],
            mode_choice: None,
            effects: vec![EffectSpec::Explore],
            duration: None,
        },
        "activated.target_explores",
        "explore.target",
    )
}
