use crate::{
    AbilityAst, EffectSpec, StaticControllerScope, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector,
};

pub(crate) fn targeting_after_combat_only() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: source_selector(),
            effects: vec![StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked],
        }),
        "static.cant_be_targeted_by_spells_unless_attacked_or_blocked",
        "targeting.combat_history_restriction",
    )
}

fn source_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: Vec::new(),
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
        object_relation: StaticObjectRelation::Source,
    }
}
