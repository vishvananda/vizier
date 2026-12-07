//! Opus is an ability word. Its payment guard reads an immutable cast observation.
use crate::{EffectCondition, EffectSpec};

#[path = "compiler_opus_lower.rs"]
mod lowering;
pub(super) use lowering::lower;

pub(super) fn has_payment_condition(effects: &[EffectSpec]) -> bool {
    effects.iter().any(|effect| matches!(effect,
        EffectSpec::Conditional { condition, .. } if matches!(condition.unnegated(), EffectCondition::TriggeringSpellManaSpentAtLeast(_))
    ))
}

#[cfg(test)]
#[path = "compiler_opus_tests.rs"]
pub(crate) mod tests;
