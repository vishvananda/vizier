use crate::{
    AbilityAst, EffectSpec, PermanentType, StaticControllerScope, StaticPermanentEffect,
    StaticPermanentSelector,
};

pub(crate) fn source_color_restriction(
    origin: crate::StaticTargetingOrigin,
    color: crate::ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: source_selector(),
            effects: vec![StaticPermanentEffect::RestrictTargetingByColor { origin, color }],
        }),
        "static.cant_be_targeted_by_source_color",
        "targeting.source_color_prohibition",
    )
}

fn source_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Enchantment],
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation: crate::StaticObjectRelation::Source,
    }
}
