//! The keyword's condition is retained as a typed outside-game permission.
use crate::{AbilityAst, AbilityZone, EffectSpec, StaticRuleEffect};

pub(crate) fn companion(
    condition: vizier_content_magic::CompanionCondition,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::Companion(condition)),
            vec![AbilityZone::Sideboard],
        ),
        "keyword.companion",
        "keyword.companion",
    )
}
