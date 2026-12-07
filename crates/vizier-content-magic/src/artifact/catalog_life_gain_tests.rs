use super::*;

#[test]
pub(crate) fn life_gain_event_has_a_distinct_round_trip_tag() {
    let trait_tag = ability_trait_tag(AbilityTrait::ShortCardNameSelfReference);
    assert_eq!(trait_tag, 18);
    assert_eq!(
        decode_ability_trait(trait_tag).unwrap(),
        AbilityTrait::ShortCardNameSelfReference
    );
    let tag = trigger_event_tag(TriggerEventKind::LifeGain);
    assert_eq!(tag, 24);
    assert_eq!(TriggerEventKind::LifeGain.tag(), tag);
    assert_ne!(tag, trigger_event_tag(TriggerEventKind::LifeChange));
    assert_eq!(
        decode_trigger_event(tag).unwrap(),
        TriggerEventKind::LifeGain
    );
    assert_eq!(
        decode_trigger_event(16).unwrap(),
        TriggerEventKind::LifeChange
    );
}
