//! Conditional instant timing and the cleanup sacrifice are one printed rule.
use crate::{AbilityAst, AbilityZone, EffectSpec, StaticRuleEffect};

pub(crate) fn cleanup_sacrifice() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::StaticEffectDiscardMayTopdeck(StaticRuleEffect::FlashWithCleanupSacrifice),
            vec![
                AbilityZone::Hand,
                AbilityZone::Library,
                AbilityZone::Graveyard,
                AbilityZone::Exile,
                AbilityZone::Stack,
            ],
        ),
        "static.flash_cleanup_sacrifice",
        "casting.flash_cleanup_sacrifice",
    )
}

pub(super) fn scheduled(spec: &crate::AbilitySpec) -> bool {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::FlashWithCleanupSacrifice
        )]
    )
}
