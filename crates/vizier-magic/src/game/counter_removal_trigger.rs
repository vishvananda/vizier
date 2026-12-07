//! Observe last-counter removal after the applicable rules event.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::{
    CommittedEvent, CounterKindId, MagicEventKind, ObjectReference, ObjectRole, RulesSource,
};
use vizier_content_magic::{AbilityZone, TriggerEventKind, TriggerSubject};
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
        for ability in current
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            let Some(trigger) = &ability.trigger else {
                continue;
            };
            if let TriggerEventKind::LastCounterRemoved(counter) = trigger.event
                && super::source_counter::kind_id(counter) == self.kind
                && trigger.subject == TriggerSubject::Source
                && ability
                    .active_zones
                    .zones
                    .contains(&AbilityZone::Battlefield)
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
        }
        Ok(())
    }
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
