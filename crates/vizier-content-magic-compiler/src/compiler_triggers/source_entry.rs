//! Canonical source-entry trigger construction.
use super::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerConditionSpec, TriggerControllerScope, TriggerSpec, TriggerSubject,
};

pub(crate) fn source_entry_trigger_ast(
    intervening_condition: Option<TriggerConditionSpec>,
    object_filter: Option<TargetSpecPredicate>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    source_entry_with_events(intervening_condition, object_filter, Vec::new(), effects)
}

pub(crate) fn source_entry_or_attack_trigger_ast(effect: EffectSpec) -> AbilityAst {
    source_entry_with_events(
        None,
        None,
        vec![crate::TriggerEventKind::AttackersDeclared],
        vec![effect],
    )
}

fn source_entry_with_events(
    intervening_condition: Option<TriggerConditionSpec>,
    object_filter: Option<TargetSpecPredicate>,
    additional_events: Vec<crate::TriggerEventKind>,
    effects: Vec<EffectSpec>,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition,
            from_zone: None,
            to_zone: Some(AbilityZone::Battlefield),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        effects,
    )
}
