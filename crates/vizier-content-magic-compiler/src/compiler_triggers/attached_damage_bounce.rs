//! Return a creature controlled by the player damaged by the enchanted creature.

use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject, ZoneMoveDestination,
};

pub(crate) fn return_creature(
    predicate: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::Damage,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::Player),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::AttachedCreatureDamage,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    let ast = crate::ability_spec::trigger_ast_with_targets(
        trigger,
        vec![crate::ability_spec::one(predicate)],
        vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
            ZoneMoveDestination::OwnerHand.into(),
        ))],
    );
    (
        ast,
        "trigger.attached_damage_return_creature_of_damaged_player",
        "trigger.attached_damage_return_creature_of_damaged_player",
    )
}

#[cfg(test)]
#[path = "attached_damage_bounce_tests.rs"]
pub(crate) mod tests;
