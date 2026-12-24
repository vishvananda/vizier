//! Conditional instant timing and the cleanup sacrifice are one printed rule.
use crate::{EffectSpec, StaticRuleEffect};

pub(super) fn scheduled(spec: &crate::AbilitySpec) -> bool {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::FlashWithCleanupSacrifice
        )]
    )
}
