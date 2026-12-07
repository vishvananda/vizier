use super::{DelayedTiming, ScheduledAction, ScheduledFollowup, ScheduledPlan};
use crate::{AbilityKind, AbilitySpec, EffectSpec};

pub(super) fn source_sacrifice_damage(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || spec.activation.is_some()
        || spec.trigger.is_none()
        || !spec.targets.is_empty()
    {
        return None;
    }
    let (boundary, _) = crate::compiler_triggers::source_sacrifice_damage_pair(&spec.effects)?;
    Some(ScheduledPlan::new(
        super::super::schedule_linked_program(boundary, spec.kind),
        DelayedTiming::Boundary(boundary),
        ScheduledAction::Effects(vec![
            EffectSpec::SacrificeBoundObject,
            match &spec.effects[0] {
                EffectSpec::ScheduleEffect {
                    effect: crate::ScheduledPayload::Resolve(effect),
                    ..
                } => effect.as_ref().clone(),
                _ => unreachable!("source-sacrifice damage pair was checked"),
            },
        ]),
    ))
}

pub(super) fn enchanted_combat_destroy_counter(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || spec.activation.is_some()
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || spec.effects.as_slice() != [EffectSpec::CreateDelayedDestroy]
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::CombatBlock
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || !matches!(
            trigger.object_filter.as_ref(),
            Some(crate::TargetSpecPredicate::CreatureToughnessAtMost {
                maximum: 3,
                controller: crate::TargetSpecControllerRelation::Any,
            })
        )
    {
        return None;
    }
    let boundary = vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat);
    Some(
        ScheduledPlan::new(
            vizier_content_magic::combat_destruction_followup::observe_combat(),
            DelayedTiming::Boundary(boundary),
            ScheduledAction::DestroyTargetAndArmCounter,
        )
        .with_followup(ScheduledFollowup::CounterSourceAtNextEndStep),
    )
}
