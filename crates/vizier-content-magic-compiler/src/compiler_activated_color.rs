use crate::ability_spec::{activated_effects, one};
use crate::{
    AbilityAst, EffectSpec, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate,
};

pub(crate) fn target_color_choice(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![one(TargetSpecPredicate::PermanentCharacteristics {
                required_types: Vec::new(),
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: TargetSpecControllerRelation::SourceController,
                owner: TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            })],
            vec![EffectSpec::ScalarValueChoice(
                crate::compiler_value_choice::target_color_and_set(),
            )],
            None,
        ),
        "activated.target_color_choice",
        "continuous.target_color_choice",
    )
}
