use crate::{
    AbilityAst, EffectSpec, ResolutionPaymentSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerSpec, TriggerSubject,
};

pub(crate) fn spell_cast_trigger_ast(
    object_filter: TargetSpecPredicate,
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<ResolutionPaymentSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    spell_cast_trigger_ast_with_targets(
        object_filter,
        controller_scope,
        resolution_payment,
        Vec::new(),
        effect,
    )
}

pub(crate) fn spell_cast_trigger_ast_with_targets(
    object_filter: TargetSpecPredicate,
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<ResolutionPaymentSpec>,
    targets: Vec<crate::TargetSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    crate::ability_spec::trigger_ast_with_targets(
        TriggerSpec {
            event: crate::TriggerEventKind::SpellCast,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(object_filter),
            controller_scope,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment,
            resolution_sacrifice: None,
        },
        targets,
        vec![effect],
    )
}
