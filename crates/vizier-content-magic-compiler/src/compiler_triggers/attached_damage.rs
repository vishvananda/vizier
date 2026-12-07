//! Damage triggers whose subject is the object this Aura enchants.

use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn backfire() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            attached_damage_trigger(
                TriggerControllerScope::SourceController,
                Some(TargetSpecPredicate::Player),
            ),
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToCapturedDamage {
                    player: TriggerPlayer::SubjectController,
                },
            }],
        ),
        "trigger.attached_creature_damage_to_controller",
        "trigger.attached_damage_controller_damage",
    )
}

fn attached_damage_trigger(
    controller_scope: TriggerControllerScope,
    object_filter: Option<TargetSpecPredicate>,
) -> TriggerSpec {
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
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter,
        controller_scope,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}
