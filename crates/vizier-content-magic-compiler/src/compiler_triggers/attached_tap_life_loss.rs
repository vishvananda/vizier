use crate::{
    AbilityAst, EffectSpec, PermanentType, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn trigger(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::PermanentTapped,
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
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Land,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
        ),
        "trigger.attached_land_becomes_tapped_lose_life",
        "trigger.attached_tap_life_loss",
    )
}
