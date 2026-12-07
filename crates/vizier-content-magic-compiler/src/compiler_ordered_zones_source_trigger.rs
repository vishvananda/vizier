//! Source zone-change trigger metadata shared by ordered-zone clauses.
use crate::{
    AbilityZone, SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};

pub(super) fn source_zone_trigger(to_zone: Option<AbilityZone>) -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: (to_zone == Some(AbilityZone::Any)).then_some(AbilityZone::Battlefield),
        to_zone,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}
