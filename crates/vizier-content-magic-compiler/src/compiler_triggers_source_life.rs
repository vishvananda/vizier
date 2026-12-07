use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn leave_loss(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            }],
        ),
        "trigger.source_leaves_battlefield_lose_life",
        "trigger.source_departure_controller_life",
    )
}

#[cfg(test)]
#[path = "compiler_triggers_source_life_tests.rs"]
pub(crate) mod tests;
