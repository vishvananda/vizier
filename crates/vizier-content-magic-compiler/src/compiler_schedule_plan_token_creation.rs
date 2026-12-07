use super::{DelayedTiming, ScheduledAction, ScheduledPlan};
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn activated_token_creation(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || spec.trigger.is_some()
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration.is_some()
    {
        return None;
    }
    let [
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(effect.as_ref(), EffectSpec::CreateToken { .. }) {
        return None;
    }
    Some(ScheduledPlan::new(
        super::schedule_linked_program(*boundary, AbilityKind::Activated),
        DelayedTiming::Boundary(*boundary),
        ScheduledAction::Effect(effect.as_ref().clone()),
    ))
}
