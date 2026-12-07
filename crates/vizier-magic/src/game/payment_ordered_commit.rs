//! Move the checked ordinary source prefix into the command's atomic reducer.

use std::collections::BTreeMap;

use vizier_core::ObjectId;

use super::{super::command::InitialMutation, ManaSourcePaymentPlan};
use crate::state::{LastKnownId, MagicEventKind, ObjectReference};

impl ManaSourcePaymentPlan {
    /// The second window's snapshots were allocated from the first window's
    /// staged endpoint. Only its indexes into the local buffers need rebasing.
    pub(super) fn append_ordered_sources(&mut self, mut next: Self) {
        let event_offset = self.mutations.len();
        let zone_offset = self.zone_change_batches.len();
        self.ordered_source_ends.extend(
            next.ordered_source_ends
                .drain(..)
                .map(|(events, zones)| (event_offset + events, zone_offset + zones)),
        );
        self.ordered_departures.append(&mut next.ordered_departures);
        self.mutations.append(&mut next.mutations);
        self.zone_change_batches
            .append(&mut next.zone_change_batches);
        self.mana_activations.append(&mut next.mana_activations);
        self.delve.append(&mut next.delve);
    }

    pub(in crate::game) fn take_payment_prefix(&mut self) -> Vec<InitialMutation> {
        let Some(&(events, zones)) = self.ordered_source_ends.last() else {
            return Vec::new();
        };
        if !self
            .ordered_source_ends
            .windows(2)
            .any(|pair| pair[0].1 > 0 && pair[0].0 != pair[1].0)
        {
            return Vec::new();
        }
        let mut events = self.mutations.drain(..events);
        let mut zones = self.zone_change_batches.drain(..zones);
        let mut staged = Vec::new();
        let (mut event_at, mut zone_at) = (0, 0);
        for (event_end, zone_end) in self.ordered_source_ends.drain(..) {
            if event_at != event_end {
                staged.push(InitialMutation::Events(
                    events.by_ref().take(event_end - event_at).collect(),
                ));
                event_at = event_end;
            }
            staged.extend(
                zones
                    .by_ref()
                    .take(zone_end - zone_at)
                    .map(InitialMutation::ZoneChanges),
            );
            zone_at = zone_end;
        }
        drop(events);
        rebind_spending(&mut self.mutations, &self.ordered_departures);
        staged
    }
}

fn rebind_spending(mutations: &mut [MagicEventKind], retained: &BTreeMap<ObjectId, LastKnownId>) {
    if retained.is_empty() {
        return;
    }
    for mutation in mutations {
        if let MagicEventKind::ManaChanged { before, after, .. } = mutation {
            for unit in before.iter_mut().chain(after) {
                if let ObjectReference::Live(source) = unit.source
                    && let Some(id) = retained.get(&source)
                {
                    unit.source = ObjectReference::LastKnown(*id);
                }
                if let Some(reference) = unit
                    .cast_only
                    .as_mut()
                    .and_then(|restriction| restriction.spell.as_mut())
                    && let ObjectReference::Live(spell) = *reference
                    && let Some(id) = retained.get(&spell)
                {
                    *reference = ObjectReference::LastKnown(*id);
                }
            }
        }
    }
}
