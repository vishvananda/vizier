use crate::{
    AbilityAst, EffectSpec, PermanentType, StaticControllerScope, StaticPermanentSelector,
};

pub(crate) fn attack_as_though_haste_unless_entered_this_turn()
-> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticAttachedCanAttackAsThoughHaste {
            selector: source_creature_selector(),
            unless_entered_this_turn: true,
        }),
        "static.can_attack_as_though_haste_unless_entered_this_turn",
        "combat.ignore_summoning_sickness_unless_entered_this_turn",
    )
}

pub(crate) fn source_creature_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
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
