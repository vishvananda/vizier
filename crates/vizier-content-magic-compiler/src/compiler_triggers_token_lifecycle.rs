//! Source-created token lifecycle triggers.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn exile_on_source_departure() -> (AbilityAst, &'static str, &'static str) {
    (
        trigger(
            TriggerSubject::Source,
            EffectSpec::RelocateTokensCreatedBySource,
        ),
        "trigger.source_leaves_exile_created_tokens",
        "token.exile_created_on_source_leave",
    )
}

pub(crate) fn sacrifice_on_token_departure() -> (AbilityAst, &'static str, &'static str) {
    (
        trigger(
            TriggerSubject::TokenCreatedBySource,
            EffectSpec::ForceSourceToBeSacrificed,
        ),
        "trigger.created_token_leaves_sacrifice_source",
        "trigger.created_object_leaves_force_source_sacrifice",
    )
}

fn trigger(subject: TriggerSubject, effect: EffectSpec) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: TriggerActivationCostFilter::Any,
            activation_kind_filter: TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: None,
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}
