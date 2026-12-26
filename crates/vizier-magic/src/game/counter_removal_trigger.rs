//! Observe last-counter removal after the applicable rules event.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::{
    CommittedEvent, CounterKindId, MagicEventKind, ObjectReference, ObjectRole, RulesSource,
    ZoneKind,
};
use vizier_content_magic::{
    AbilityZone, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId};

pub(in crate::game) struct LastRemoval {
    object: ObjectId,
    kind: CounterKindId,
    sequence: EventSeq,
}

impl LastRemoval {
    pub(in crate::game) fn from_event(event: &CommittedEvent) -> Option<Self> {
        let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } = &event.kind
        else {
            return None;
        };
        (before.get() > 0 && after.get() == 0).then_some(Self {
            object: *object,
            kind: *kind,
            sequence: event.sequence,
        })
    }

    /// The removal that damage made: it changes no counter by a counter event.
    pub(in crate::game) fn by_damage(object: ObjectId, sequence: EventSeq) -> Self {
        Self {
            object,
            kind: super::battle::DEFENSE_COUNTER,
            sequence,
        }
    }

    pub(in crate::game) fn is_state_based_cancellation(&self, source: &RulesSource) -> bool {
        *source == RulesSource::Rule(super::state_based::STATE_BASED_RULE)
            && super::state_based::counter_cancellation::is_opposing_kind(self.kind)
    }

    pub(in crate::game) fn collect(
        self,
        query: RulesQuery<'_>,
        output: &mut Vec<ObservedTrigger>,
    ) -> Result<(), EngineFault> {
        let Some(state) = query.object(self.object) else {
            return Ok(());
        };
        if !matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
            return Ok(());
        }
        let current = query
            .current_characteristics(self.object)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        for ability in query
            .ability_instances(self.object, &current.abilities, |ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    matches!(trigger.event, TriggerEventKind::LastCounterRemoved(counter)
                        if super::source_counter::kind_id(counter) == self.kind)
                        && trigger.subject == TriggerSubject::Source
                }) && ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
            })
            .map_err(|_| EngineFault::Characteristics)?
        {
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(self.object),
                controller,
                caused_by: self.sequence,
                captured: Vec::new(),
            });
        }
        Ok(())
    }
}

/// "Whenever a time counter is removed from this card while it's exiled": the
/// owner's triggers, one for each counter or one for the event (rules 113.8
/// and 603.2c).
///
/// Work: one visit of the events, and one of the abilities of each exiled card
/// that loses a counter. The triggers are linear in the removed counters.
pub(super) fn collect_in_exile(
    query: RulesQuery<'_>,
    events: &[CommittedEvent],
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for event in events {
        let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            by,
        } = &event.kind
        else {
            continue;
        };
        let removed = before.get().saturating_sub(after.get());
        if removed <= 0
            || query
                .object(*object)
                .is_none_or(|state| state.location != query.location(ZoneKind::Exile, None))
        {
            continue;
        }
        let Some(definition) = query.card_definition(*object) else {
            continue;
        };
        for ability in query.pack.abilities(definition) {
            let Some(trigger) = ability.trigger.as_ref() else {
                continue;
            };
            let each = if let TriggerEventKind::CounterRemoved(counter) = trigger.event {
                (super::source_counter::kind_id(counter) == *kind).then_some(true)
            } else if let TriggerEventKind::CountersRemoved(counter) = trigger.event {
                (super::source_counter::kind_id(counter) == *kind).then_some(false)
            } else if let TriggerEventKind::LastCounterRemoved(counter) = trigger.event {
                (super::source_counter::kind_id(counter) == *kind && after.get() == 0)
                    .then_some(false)
            } else {
                None
            };
            let Some(each) = each else {
                continue;
            };
            if trigger.subject != TriggerSubject::Source
                || ability.active_zones.zones != [AbilityZone::Exile]
            {
                continue;
            }
            let owner = query.owner(*object).ok_or(EngineFault::TriggerPlayer)?;
            if let Some(TriggerObservationCondition::CountersBy(scope)) =
                trigger.observation_condition
                && !by.is_some_and(|by| super::counter_actor::stands(query, scope, owner, by))
            {
                continue;
            }
            let observed = ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(*object),
                controller: owner,
                caused_by: event.sequence,
                captured: (!each)
                    .then(|| {
                        super::counter_placement_triggers::amount_input(
                            query.pack, ability, removed,
                        )
                    })
                    .flatten()
                    .into_iter()
                    .collect(),
            };
            for _ in 0..if each { removed } else { 1 } {
                output.push(observed.clone());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn collect(
    query: RulesQuery<'_>,
    event: &CommittedEvent,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    if let Some(removal) = LastRemoval::from_event(event) {
        removal.collect(query, output)?;
    }
    Ok(())
}
