use super::*;

#[test]
fn untap_limit_requires_the_source_transition_and_one_event() {
    let limits = ir::TriggerLimits {
        per_turn: Some(1),
        total: None,
    };
    let mut valid = source_transition(TriggerEventKind::BecomesUntapped);
    limit(&mut Lowering::default(), &limits, Some(&mut valid)).unwrap();
    assert_eq!(
        valid.spec.observation_condition,
        Some(TriggerObservationCondition::OnlyOnceEachTurn)
    );

    let mut other = source_transition(TriggerEventKind::BecomesUntapped);
    other.spec.subject = TriggerSubject::Any;
    assert!(limit(&mut Lowering::default(), &limits, Some(&mut other)).is_err());
    let mut multiple = source_transition(TriggerEventKind::BecomesUntapped);
    multiple
        .spec
        .additional_events
        .push(TriggerEventKind::PermanentTapped);
    assert!(limit(&mut Lowering::default(), &limits, Some(&mut multiple)).is_err());
    let mut wrong_limit = source_transition(TriggerEventKind::BecomesUntapped);
    let twice = ir::TriggerLimits {
        per_turn: Some(2),
        total: None,
    };
    assert!(limit(&mut Lowering::default(), &twice, Some(&mut wrong_limit)).is_err());
}

#[test]
fn modal_alternatives_require_the_same_unqualified_source() {
    let mut entry = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    entry.to_zone = Some(AbilityZone::Battlefield);
    let attack = spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source);
    let mut trigger = NodeTrigger::single(entry, true);
    trigger.alternatives.push(attack);
    assert!(trigger.supports_modes());
    trigger.alternatives[0].subject = TriggerSubject::Any;
    assert!(!trigger.supports_modes());
    trigger.alternatives[0].subject = TriggerSubject::Source;
    trigger.captures = Some(vec![crate::TriggerCapture::DefendingPlayer]);
    assert!(!trigger.supports_modes());
    trigger.captures = None;
    trigger.spec.from_zone = Some(AbilityZone::Graveyard);
    assert!(!trigger.supports_modes());
}
