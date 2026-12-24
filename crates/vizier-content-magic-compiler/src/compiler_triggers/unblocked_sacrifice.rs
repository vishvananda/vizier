use crate::{
    EffectRecipient, EffectSpec, ResolutionSacrificeChooser, ResolutionSacrificeOutcome,
    TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerSubject,
};
use vizier_rules::{ActionKind, Program, ProgramKind};

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::AttackerUnblocked
                && trigger.additional_events.is_empty()
                && trigger.subject == TriggerSubject::Source
                && trigger.controller_scope == TriggerControllerScope::Any
        })
        || !spec.resolution_sacrifice.as_ref().is_some_and(|sacrifice| {
            sacrifice.predicate == TargetSpecPredicate::Permanent
                && sacrifice.controller == TriggerPlayer::AbilityController
                && sacrifice.chooser == ResolutionSacrificeChooser::Controller
                && !sacrifice.exclude_source
                && sacrifice.source_only
                && sacrifice.minimum == 0
                && sacrifice.effect_on == ResolutionSacrificeOutcome::Sacrificed
        })
    {
        return None;
    }
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetSpecPredicate::DefendingPlayerCreature
        || spec.effects.as_slice()
            != [EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: false,
            }]
    {
        return None;
    }
    Some(crate::compiler_effects::target_bool_action_program(
        ActionKind::DestroyObject,
        false,
        ProgramKind::TriggerResolution,
    ))
}
