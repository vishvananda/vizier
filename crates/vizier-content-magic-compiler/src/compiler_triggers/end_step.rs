//! End-step triggers whose subject is the source permanent itself.

use crate::{
    AbilityKind, AbilityZone, EffectSpec, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject,
};

pub(crate) fn lower_object_set_destroy(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Triggered
        || spec.active_zones != [AbilityZone::Battlefield]
        || !spec.targets.is_empty()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.object_filter.is_some()
        || trigger.resolution_payment.is_some()
        || trigger.resolution_sacrifice.is_some()
    {
        return None;
    }
    let [
        EffectSpec::DestroyObjectSet {
            method: crate::ObjectSetDestruction::Immediate,
            selector,
            conditions,
            regeneration_allowed,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    crate::compiler_schedule::end_step_object_set_destroy_program(
        selector,
        conditions,
        *regeneration_allowed,
    )
}
