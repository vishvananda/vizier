//! The events of one ability that share an observer, and the events that two
//! observers may not both see (rules 603.2, 700.11 and 702.55).

use oracle_ir_grammar::model::ir;

use super::{NodeTrigger, spec};
use crate::{
    AbilityZone, PermanentType, TargetSpecPredicate, TriggerEventKind, TriggerObservationCondition,
    TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn haunted_death() -> TriggerSpec {
    let mut death = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    death.from_zone = Some(AbilityZone::Battlefield);
    death.to_zone = Some(AbilityZone::Graveyard);
    death.observation_condition = Some(TriggerObservationCondition::HauntedCreatureDies);
    death
}

/// Rule 702.55. One printed payoff has two distinct observers. Neither
/// observer makes the source available as a permanent to the shared body.
pub(super) fn entry_or_haunted_death(events: &[ir::EventSpec]) -> Option<NodeTrigger> {
    use ir::{EventSpec::ZoneChange, EventZone, ObjectFilter};
    let [first, second] = events else { return None };
    let entry = |event: &ir::EventSpec| {
        matches!(
            event,
            ZoneChange {
                from: None,
                to: EventZone::Battlefield,
                objects: ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        )
    };
    let dies = |event: &ir::EventSpec| {
        matches!(
            event,
            ZoneChange {
                from: Some(EventZone::Battlefield),
                to: EventZone::Graveyard,
                objects: ObjectFilter::State(ir::ObjectState::HauntedBySource),
            }
        )
    };
    if !(entry(first) && dies(second) || entry(second) && dies(first)) {
        return None;
    }
    let mut arrives = spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    arrives.to_zone = Some(AbilityZone::Battlefield);
    let mut trigger = NodeTrigger::single(arrives, false);
    trigger.alternatives.push(haunted_death());
    Some(trigger)
}

/// Full unlock has no object of its own to filter. The entry observer checks
/// its enchantment predicate, while the unlock observer checks just the
/// controller of the same ability (rule 700.11).
pub(super) fn join_full_unlock(merged: &mut Vec<TriggerSpec>) {
    if let [entry, unlock] = merged.as_mut_slice()
        && unlock.event == TriggerEventKind::RoomFullyUnlocked
        && entry.event == TriggerEventKind::ZoneChange
        && entry.to_zone == Some(AbilityZone::Battlefield)
        && entry.from_zone.is_none()
        && entry.subject == TriggerSubject::Any
        && entry.controller_scope == unlock.controller_scope
        && !entry.exclude_source
        && entry.additional_events.is_empty()
        && matches!(&entry.object_filter, Some(TargetSpecPredicate::PermanentTypes(types))
            if types.as_slice() == [PermanentType::Enchantment])
    {
        entry.additional_events.push(unlock.event);
        merged.truncate(1);
    }
}

/// Whether `other` cannot observe the move that the sacrifice observer sees,
/// or joins it in one observer. A sacrifice never puts a permanent onto the
/// battlefield. "This creature or another creature" is one observer of the
/// source or a matching permanent, so it fires once for each sacrifice.
pub(super) fn disjoint_from_sacrifice(sacrifice: &TriggerSpec, other: &TriggerSpec) -> bool {
    use TriggerSubject::{Any, Source};
    sacrifice.zone_change_reason == ZoneChangeReasonFilter::Sacrifice
        && (other.to_zone == Some(AbilityZone::Battlefield)
            || other.zone_change_reason == ZoneChangeReasonFilter::Sacrifice
                && other.from_zone == sacrifice.from_zone
                && other.to_zone == sacrifice.to_zone
                && other.controller_scope == sacrifice.controller_scope
                && matches!(
                    (sacrifice.subject, other.subject),
                    (Source, Any) | (Any, Source)
                ))
}

/// The side of damage that the body names, where each event says the same.
pub(super) fn shared_damage_side(events: &[NodeTrigger]) -> Option<ir::DamageSubject> {
    let side = events.first()?.damage_subject?;
    events
        .iter()
        .all(|event| event.damage_subject == Some(side))
        .then_some(side)
}
