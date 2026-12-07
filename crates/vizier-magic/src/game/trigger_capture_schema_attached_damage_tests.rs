use super::damage;
use crate::state::{ObjectReference, TypedValue};
use vizier_content_magic::{
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_core::ObjectId;

pub(super) fn attached_damage_capture_accepts_a_subject_object_and_amount() {
    let trigger = TriggerDefinition {
        event: TriggerEventKind::Damage,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        captures: Vec::new(),
        observation_condition: None,
    };
    let values = [
        TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(7, 1))),
        TypedValue::Integer(2.into()),
    ];

    assert!(damage::valid(&trigger, &values, true, true));
    assert!(!damage::valid(&trigger, &values, true, false));
    let player_values = [
        TypedValue::Player(vizier_core::PlayerId(1)),
        TypedValue::Integer(2.into()),
    ];
    assert!(damage::valid(&trigger, &player_values, true, false));
    assert!(!damage::valid(&trigger, &player_values, true, true));
}
