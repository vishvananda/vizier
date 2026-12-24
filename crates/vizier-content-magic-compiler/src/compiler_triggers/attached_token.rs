use crate::{EffectSpec, ResolutionNumberExpression, TriggerEventKind, TriggerSubject};

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    let [
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(1),
            token,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered
        && spec.targets.is_empty()
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.subject == TriggerSubject::AttachedObject
        && token.copy_target)
        .then(vizier_content_magic::attached_token_copy_program::program)
}
