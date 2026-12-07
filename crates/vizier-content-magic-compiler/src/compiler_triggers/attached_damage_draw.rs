use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn optional_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::Damage,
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
                object_filter: Some(TargetSpecPredicate::OpponentPlayer),
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::OptionalDraw {
                recipient: EffectRecipient::AbilityController,
                count: 1,
            }],
        ),
        "trigger.attached_creature_damage_opponent_may_draw",
        "trigger.attached_damage_optional_draw",
    )
}
