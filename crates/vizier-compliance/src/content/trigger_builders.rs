use super::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerConditionSpec,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject, trigger_ast,
    trigger_ast_with_effects,
};

pub(super) fn source_entry_trigger_ast(
    intervening_condition: Option<TriggerConditionSpec>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    trigger_ast_with_effects(
        TriggerSpec {
            event: TriggerEventKind::ZoneChange,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
            activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition,
            from_zone: None,
            to_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
            zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effects,
    )
}

pub(in crate::content) fn source_death_trigger_ast(effect: EffectSpec) -> AbilityAst {
    trigger_ast(
        TriggerSpec {
            event: TriggerEventKind::ZoneChange,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
            activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
            to_zone: Some(vizier_content_magic::AbilityZone::Graveyard),
            zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effect,
    )
}

pub(crate) fn damage_trigger_ast(
    subject: TriggerSubject,
    object_filter: Option<TargetSpecPredicate>,
    effect: EffectSpec,
) -> AbilityAst {
    trigger_ast(
        TriggerSpec {
            event: TriggerEventKind::Damage,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
            activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
            object_filter,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effect,
    )
}
