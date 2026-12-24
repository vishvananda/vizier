//! Draw for each counter on an Aura when its enchanted creature dies.

#[cfg(test)]
use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

#[cfg(test)]
pub(crate) fn death_draw(counter: crate::CounterKind) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(
                    counter,
                )),
                recipient: EffectRecipient::AbilityController,
            })],
        ),
        "trigger.attached_creature_dies_source_counter_draw",
        "draw.attached_death_source_counter_count",
    )
}
