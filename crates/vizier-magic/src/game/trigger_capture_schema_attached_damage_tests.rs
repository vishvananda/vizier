use super::damage;
use crate::state::{ObjectReference, TypedValue};
use vizier_content_magic::{
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_core::ObjectId;

fn attached_damage() -> TriggerDefinition {
    TriggerDefinition {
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
    }
}

#[test]
fn controlled_hits_require_an_amount_exactly_when_the_program_reads_it() {
    use crate::state::TypedValue::{Integer, Player};
    let trigger = TriggerDefinition {
        subject: TriggerSubject::ControlledCreatureCombatDamage,
        controller_scope: TriggerControllerScope::SourceController,
        object_filter: Some(vizier_content_magic::TargetPredicate::Player),
        ..attached_damage()
    };
    let hit = |amount: i64| [Player(vizier_core::PlayerId(2)), Integer(amount.into())];
    let player = [Player(vizier_core::PlayerId(2))];
    assert!(damage::valid(&trigger, &hit(2), true, false));
    assert!(!damage::valid(&trigger, &hit(0), true, false));
    assert!(!damage::valid(&trigger, &hit(-1), true, false));
    assert!(!damage::valid(&trigger, &player, true, false));
    assert!(!damage::valid(&trigger, &hit(2), false, false));
    assert!(damage::valid(&trigger, &player, false, false));

    let dealer = TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(7, 1)));
    let objects = [dealer.clone(), Integer(2.into())];
    assert!(damage::valid(&trigger, &objects, true, true));
    assert!(damage::valid(&trigger, &objects[..1], false, true));
    assert!(!damage::valid(&trigger, &objects, true, false));
    assert!(!damage::valid(&trigger, &objects, false, true));
    assert!(!damage::valid(&trigger, &hit(2), true, true));
    assert!(!damage::valid(
        &trigger,
        &[dealer, Integer(0.into())],
        true,
        true
    ));
}

pub(super) fn attached_damage_capture_accepts_a_subject_object_and_amount() {
    let trigger = attached_damage();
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
