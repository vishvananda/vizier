use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, SourceTapCondition, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};

use super::ZoneChangeTriggerParts;

pub(crate) fn damage_history_counter() -> AbilityAst {
    super::zone_change_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: vec![PermanentType::Creature],
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::DamagedBySourceThisTurn,
        },
        None,
        TriggerEffect::PutPlusOneCounterOnSource,
    )
}

pub(crate) fn end_step_damage_history_return() -> (AbilityAst, &'static str, &'static str) {
    let ast = AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::StepOrPhase,
            step: Some(TriggerStep::End),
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
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::ObjectSetZoneChange {
            selection: crate::ObjectSetZoneChangeSelection::DamageDeathArrivalsThisTurn {
                damage_source: crate::EffectRecipient::Source,
                permanent_type: PermanentType::Creature,
            },
            excluded_types: Vec::new(),
            destination: crate::ZoneMoveDestination::SourceControllerBattlefield,
            reason: crate::ObjectSetZoneChangeReason::Move,
            reveal: false,
            followup: crate::ObjectSetZoneChangeFollowup::SacrificeArrivalsOnControlLoss {
                subject: crate::EffectRecipient::Source,
            },
        }],
        duration: None,
    };
    (
        ast,
        "trigger.end_step_damaged_creature_return",
        "trigger.damage_history_end_step_return_control_loss",
    )
}

pub(crate) fn upkeep_historical_damage(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageToHistoricalRecipients { amount },
            },
        ),
        "trigger.upkeep_source_historical_damage",
        "trigger.upkeep_source_historical_damage",
    )
}
