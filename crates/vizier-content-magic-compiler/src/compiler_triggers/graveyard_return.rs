//! Triggers on a permanent reaching the controller's graveyard from play.

use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerSpec, TriggerSubject,
};

pub(crate) fn owned_permanent_to_hand(
    permanent_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::ZoneChange,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: Some(
                    crate::TriggerObservationCondition::ToSourceControllersZone,
                ),
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![permanent_type])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::MoveResolutionObject {
                    object: 0,
                    destination: crate::ZoneMoveDestination::OwnerHand,
                    entry: None,
                },
            )],
        ),
        "trigger.creature_put_into_your_graveyard_return_hand",
        "trigger.zone_change_return_to_owner_hand",
    )
}
