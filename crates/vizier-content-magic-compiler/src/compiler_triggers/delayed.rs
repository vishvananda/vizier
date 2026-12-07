use crate::{
    AbilityAst, EffectRecipient, EffectSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec,
    TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn life_loss_unless_paid(
    amount: i64,
    boundary: vizier_rules::ScheduleBoundaryKind,
    cost: u32,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: TriggerEventKind::Damage,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: ZoneChangeReasonFilter::Any,
            object_filter: Some(TargetSpecPredicate::Player),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: Some((EffectRecipient::TriggerEventPlayer, cost)),
            effect: crate::ScheduledPayload::Resolve(Box::new(EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            })),
        }],
    )
}
