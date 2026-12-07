use crate::{
    AbilityKind, AbilitySpec, EffectSpec, TriggerControllerScope, TriggerStep, TriggerSubject,
};
use vizier_rules::Program;

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    let [
        EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(1),
            token,
        },
        EffectSpec::WinIfArtifactNameGroupAtLeast { minimum },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || trigger.event != crate::TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !token.copy_target
        || *minimum == 0
        || *minimum > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }

    Some(vizier_content_magic::artifact_name_group_program::program(
        *minimum,
    ))
}
