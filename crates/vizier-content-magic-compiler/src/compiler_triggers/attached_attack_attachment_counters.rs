use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};

pub(crate) fn token_on_attack(token: crate::TokenSpec) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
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
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::CreateTokenWithAttachmentCounters { token }],
        ),
        "trigger.attached_creature_attacks_create_token_with_attachment_counters",
        "object.create_token_with_attachment_counters",
    )
}
