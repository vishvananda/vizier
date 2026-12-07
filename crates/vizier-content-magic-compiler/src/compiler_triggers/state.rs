use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn land_play_trigger_ast(amount: i64) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::LandPlayed,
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
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        }],
    )
}

pub(crate) fn permanent_set_sacrifice(condition: crate::EffectCondition) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::StateTrigger,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: Some(crate::TriggerObservationCondition::PermanentSet(
                condition,
            )),
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
    )
}

pub(crate) fn source_counter_clear(
    condition: crate::EffectCondition,
    counter: crate::CounterKind,
) -> AbilityAst {
    crate::ability_spec::trigger_ast(
        TriggerSpec {
            event: crate::TriggerEventKind::StateTrigger,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: Some(crate::TriggerObservationCondition::PermanentSet(
                condition,
            )),
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        },
        vec![EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::SourceCounterCount { counter },
            maximum: None,
        }],
    )
}
