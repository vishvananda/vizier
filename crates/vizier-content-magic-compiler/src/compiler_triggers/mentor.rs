//! CR 702.134: one independent targeted attack trigger per mentor instance.
use crate::{
    AbilityAst, AbilityZone, CounterChangeAmount, CounterKind, EffectRecipient, EffectSpec,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

/// Uses the common attack observer, target revalidation and counter proposal.
/// The target need not be controlled by the mentor's controller (CR 702.134a).
#[must_use]
pub fn mentor_keyword() -> AbilityAst {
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
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: vec![crate::oracle_node::vocabulary::mentor_target()],
        mode_choice: None,
        effects: vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Target,
            },
        )],
        duration: None,
    }
}

#[cfg(test)]
#[path = "mentor_tests.rs"]
pub(crate) mod tests;
