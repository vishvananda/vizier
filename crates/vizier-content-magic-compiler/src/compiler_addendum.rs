//! Addendum is an ability word guarding ordinary typed instructions.
use crate::{AbilitySpec, EffectCondition, EffectSpec};

/// Normal and enhanced instructions; an additive rider shares the normal prefix.
pub(super) fn branches(spec: &AbilitySpec) -> Option<(AbilitySpec, AbilitySpec)> {
    if !spec.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::Conditional {
                condition: EffectCondition::SpellCastDuringOwnMainPhase,
                ..
            }
        )
    }) {
        return None;
    }
    let mut normal = spec.clone();
    let mut enhanced = spec.clone();
    normal.effects.clear();
    enhanced.effects.clear();
    for effect in &spec.effects {
        match effect {
            EffectSpec::Conditional {
                condition: EffectCondition::SpellCastDuringOwnMainPhase,
                effect,
                otherwise: None,
            } => enhanced.effects.push(*effect.clone()),
            EffectSpec::Conditional {
                condition: EffectCondition::Not(condition),
                effect,
                otherwise: None,
            } if **condition == EffectCondition::SpellCastDuringOwnMainPhase => {
                normal.effects.push(*effect.clone());
            }
            EffectSpec::Conditional { .. } => return None,
            effect => {
                normal.effects.push(effect.clone());
                enhanced.effects.push(effect.clone());
            }
        }
    }
    Some((normal, enhanced))
}

#[path = "compiler_addendum_program.rs"]
mod program;
pub(super) use program::{contributions, lower};

#[cfg(test)]
#[path = "compiler_addendum_tests.rs"]
pub(crate) mod tests;
