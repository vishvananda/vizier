use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn destroy_source_on_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::DrawCard,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: TriggerActivationCostFilter::Any,
                activation_kind_filter: TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::Source,
                regeneration_allowed: true,
            }],
        ),
        "trigger.draw_destroy_source",
        "trigger.draw_destroy_source",
    )
}
