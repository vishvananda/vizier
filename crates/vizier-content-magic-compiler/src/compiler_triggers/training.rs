//! CR 702.149: one independent trigger per training instance and attack batch.
use crate::{
    AbilityAst, AbilityZone, CounterChangeAmount, CounterKind, EffectRecipient, EffectSpec,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

/// The comparison is made only at observation; it is not an intervening if.
#[must_use]
pub fn training_keyword() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::AttackersDeclared,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::SourceWithGreaterPowerAttacker,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            },
        )],
        duration: None,
    }
}

#[cfg(test)]
#[path = "training_tests.rs"]
pub(crate) mod tests;
