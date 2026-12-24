//! A delayed ability that watches for a spell to be cast (rule 603.7).

use super::{DelayedTiming, ScheduledAction, plan::ScheduledPlan};
use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, TargetSpecPredicate,
    TriggerControllerScope,
};

pub(super) fn delayed_spell_cast_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.trigger.is_some() || !spec.targets.is_empty() {
        return None;
    }
    let duration = spec.duration.clone()?;
    let [
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event:
                crate::DelayedObjectEvent::SpellCast {
                    controller_scope,
                    object_filter,
                },
            subject: EffectRecipient::Source,
            effect,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let next_spell_copy = spec.kind == AbilityKind::Spell
        && spec.activation.is_none()
        && spec.mode_choice.is_none()
        && duration == crate::EffectDuration::UntilEndOfTurn
        && *controller_scope == TriggerControllerScope::SourceController
        && matches!(object_filter.as_ref(), TargetSpecPredicate::SpellCardTypes(types)
            if types.as_slice() == ["Instant", "Sorcery"])
        && effect.as_ref() == &EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnce);
    if !next_spell_copy && (spec.kind != AbilityKind::Activated || spec.activation.is_none()) {
        return None;
    }
    Some(ScheduledPlan::new(
        super::resolution::lower_delayed_spell_cast(
            crate::compiler_continuous_effect::duration_kind(duration.clone()),
        ),
        DelayedTiming::SpellCast {
            controller_scope: *controller_scope,
            object_filter: object_filter.clone(),
        },
        ScheduledAction::Effect(effect.as_ref().clone()),
    ))
}
