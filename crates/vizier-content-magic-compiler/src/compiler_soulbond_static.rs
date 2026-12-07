//! Printed effects shared by the two members of a soulbond pair.
use crate::{
    AbilityAst, EffectSpec, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticPermanentSelector,
};

pub(super) fn pair_ability(
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector: pair_selector(),
            granted: Box::new(granted),
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal: 0,
        },
        "static.paired_ability_grant",
        "continuous.grant_ability",
    )
}

pub(super) fn pair_modifier(
    power: i64,
    toughness: i64,
    keyword: Option<crate::GrantedKeyword>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
            power,
            toughness,
            selector: pair_selector(),
            keyword,
        }),
        "static.paired_grant",
        "continuous.static_power_toughness_keyword",
    )
}

fn pair_selector() -> StaticPermanentSelector {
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
        object_relation: StaticObjectRelation::PairedWithSource,
    }
}
