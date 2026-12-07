//! Preserve the ordinary lowering's internal definitions when gating a striation.
use crate::{AbilityAst, CompiledAbility, EffectCondition, EffectSpec};

pub(super) fn gate_static(ast: &mut AbilityAst, count: u32) -> bool {
    let guard = EffectCondition::SourceCounterCountAtLeast {
        counter: crate::CounterKind::Charge,
        count,
    };
    match ast {
        AbilityAst::StaticGrantAbility { condition, .. } if condition.is_none() => {
            *condition = Some(guard);
            true
        }
        AbilityAst::StaticEffects { effects, .. } => {
            let gated = effects
                .iter()
                .map(|effect| EffectSpec::Conditional {
                    condition: guard.clone(),
                    effect: Box::new(effect.clone()),
                    otherwise: None,
                })
                .collect::<Vec<_>>();
            // Restrictions without a conditional contribution owner must be
            // granted as ordinary abilities at the threshold instead.
            if gated
                .iter()
                .any(|effect| crate::compiler_static::lower_effect(effect).is_none())
            {
                return false;
            }
            *effects = gated;
            true
        }
        AbilityAst::ActivatedEffects { .. }
        | AbilityAst::TriggeredEffects { .. }
        | AbilityAst::SpellEffects(_)
        | AbilityAst::StaticGrantAbility { .. } => false,
    }
}

pub(super) fn hide_primary(ability: &mut CompiledAbility, index: usize) -> Option<u32> {
    if !ability.intrinsic {
        return None;
    }
    // Ordinary granted definitions use MAX - clause; scheduled definitions use
    // MAX / 2 + clause. Keep the striation's outer grant in a separate range.
    let ordinal = (u32::MAX / 4).checked_sub(u32::try_from(index).ok()?)?;
    ability.intrinsic = false;
    ability.ordinal = ordinal;
    Some(ordinal)
}
