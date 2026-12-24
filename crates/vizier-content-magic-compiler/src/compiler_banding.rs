use crate::ability_spec::static_effect_ast;
use crate::{
    AbilityAst, EffectSpec, GrantedKeyword, StaticControllerScope, StaticObjectRelation,
    StaticPermanentSelector,
};

pub(super) fn source_bands_with_other() -> AbilityAst {
    static_effect_ast(EffectSpec::StaticPowerToughness {
        power: 0,
        toughness: 0,
        selector: source_selector(),
        keyword: Some(GrantedKeyword::BandsWithOther),
    })
}

fn source_selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: Vec::new(),
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Source,
        predicate: None,
    }
}
