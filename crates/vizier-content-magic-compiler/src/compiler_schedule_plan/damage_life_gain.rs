//! A persistent watcher registered on one targeted creature for this turn.
use super::{
    AbilityKind, AbilitySpec, DelayedTiming, EffectDuration, EffectSpec, ScheduledAction,
    ScheduledPlan,
};

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let [
        EffectSpec::DelayedTrigger {
            event: crate::TriggerEventKind::Damage,
            effect,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Activated
        || spec.targets.len() != 1
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || effect.as_ref()
            != &(EffectSpec::TriggerPlayerChange {
                effect: crate::TriggerEffect::GainLifeEqualToCapturedDamage {
                    player: crate::TriggerPlayer::AbilityController,
                },
            })
    {
        return None;
    }
    Some(ScheduledPlan::new(
        vizier_content_magic::delayed_damage_life_gain::registration_program(),
        DelayedTiming::Damage,
        ScheduledAction::Effect(effect.as_ref().clone()),
    ))
}
