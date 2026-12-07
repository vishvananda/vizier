//! Ordinary keyword grants use the same subject grammar as numeric modifiers.
use crate::{AbilityAst, EffectSpec};

pub(crate) fn selected_keyword(
    selector: crate::StaticPermanentSelector,
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(keyword),
        }),
        "static.grant_keyword_selected",
        "continuous.static_keyword",
    )
}
