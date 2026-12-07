use crate::{
    AbilityAst, AbilityZone, EffectSpec, ResolutionNumberExpression, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn step_token(
    step: crate::TriggerStep,
    copy_target: bool,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::StepOrPhase,
        step: Some(step),
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: if copy_target {
            TriggerSubject::AttachedObject
        } else {
            TriggerSubject::Any
        },
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(trigger, vec![effect]),
        if copy_target {
            "trigger.attached_step_create_copy_token"
        } else {
            "trigger.attached_step_create_token"
        },
        if copy_target {
            "object.create_copy_token"
        } else {
            "object.create_token"
        },
    )
}

pub(crate) fn attached_creature_death_token(
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: Some(AbilityZone::Battlefield),
        to_zone: Some(AbilityZone::Graveyard),
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ])),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast(trigger, vec![effect]),
        "trigger.attached_creature_dies_create_token",
        "object.create_token",
    )
}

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
