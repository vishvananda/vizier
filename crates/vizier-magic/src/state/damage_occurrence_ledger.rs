//! Stable occurrence identities for a damage replacement transaction.
//!
//! The damage driver uses this transient view to address and modify one hit.
//! The retained cursor stores applied keys; split and merge transformations
//! require an explicit ancestry contract before they can be admitted.
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::ProgramId;
use vizier_core::ObjectId;

use super::{DamageEvent, DamageRecipient, DamageSourceAssignment, GameInt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DamageOccurrenceId(pub(crate) u32);

/// A single static replacement effect, independent of the occurrence it sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DamageReplacementKey {
    pub(crate) source: ObjectId,
    pub(crate) program: ProgramId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DamageOccurrence {
    pub(crate) assignment: DamageSourceAssignment,
    pub(crate) consumed: BTreeSet<DamageReplacementKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DamageOccurrenceLedger {
    pub(crate) next_id: u32,
    pub(crate) entries: BTreeMap<DamageOccurrenceId, DamageOccurrence>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DamageOccurrenceError {
    InvalidEvent,
    InvalidOccurrence,
    InvalidAmount,
    AlreadyConsumed,
    Capacity,
}

impl DamageOccurrenceLedger {
    pub(crate) fn from_event(event: &DamageEvent) -> Result<Self, DamageOccurrenceError> {
        if !event.results.is_empty() || !event.prevention.is_empty() {
            return Err(DamageOccurrenceError::InvalidEvent);
        }
        let mut ledger = Self {
            next_id: 1,
            entries: BTreeMap::new(),
        };
        for assignment in &event.assignments {
            for recipient in &assignment.recipients {
                if amount(recipient) < 0 {
                    return Err(DamageOccurrenceError::InvalidAmount);
                }
                let mut one = assignment.clone();
                one.recipients = vec![*recipient];
                let id = ledger.allocate()?;
                ledger.entries.insert(
                    id,
                    DamageOccurrence {
                        assignment: one,
                        consumed: BTreeSet::new(),
                    },
                );
            }
        }
        Ok(ledger)
    }

    /// Structural validation is required before accepting a restored ledger.
    pub(crate) fn is_valid(&self) -> bool {
        self.next_id > 0
            && u16::try_from(self.entries.len()).is_ok()
            && self.entries.iter().all(|(id, entry)| {
                id.0 > 0 && id.0 < self.next_id
                    && u16::try_from(entry.consumed.len()).is_ok()
                    && matches!(entry.assignment.recipients.as_slice(), [recipient] if amount(recipient) >= 0)
            })
    }

    /// Rebuild an unredirected proposal without merging equal hits or changing
    /// assignment grouping. This is a structural check, not authority for a
    /// restored cursor: the game must separately authenticate every consumed
    /// effect against its retained replacement-choice history.
    ///
    /// Splits and redirects need their own provenance-aware projection and are
    /// deliberately refused here.
    pub(crate) fn materialize_unredirected(
        &self,
        original: &DamageEvent,
    ) -> Result<DamageEvent, DamageOccurrenceError> {
        if !self.is_valid() || !original.results.is_empty() || !original.prevention.is_empty() {
            return Err(DamageOccurrenceError::InvalidEvent);
        }
        let mut rebuilt = original.clone();
        let mut entries = self.entries.iter();
        let mut expected_id = 1_u32;
        for assignment in &mut rebuilt.assignments {
            let template = assignment.clone();
            for recipient in &mut assignment.recipients {
                let Some((id, entry)) = entries.next() else {
                    return Err(DamageOccurrenceError::InvalidEvent);
                };
                if id.0 != expected_id {
                    return Err(DamageOccurrenceError::InvalidEvent);
                }
                expected_id = expected_id
                    .checked_add(1)
                    .ok_or(DamageOccurrenceError::Capacity)?;
                let [actual] = entry.assignment.recipients.as_slice() else {
                    return Err(DamageOccurrenceError::InvalidEvent);
                };
                let mut expected_assignment = template.clone();
                expected_assignment.recipients = vec![*recipient];
                let mut actual_assignment = entry.assignment.clone();
                let actual_amount = amount(actual);
                set_amount(&mut actual_assignment.recipients[0], amount(recipient));
                let mut expected_amount = amount(recipient);
                for _ in &entry.consumed {
                    if expected_amount <= 0 {
                        return Err(DamageOccurrenceError::InvalidAmount);
                    }
                    expected_amount = expected_amount
                        .checked_mul(2)
                        .ok_or(DamageOccurrenceError::InvalidAmount)?;
                }
                if actual_assignment != expected_assignment || actual_amount != expected_amount {
                    return Err(DamageOccurrenceError::InvalidEvent);
                }
                set_amount(recipient, actual_amount);
            }
        }
        if entries.next().is_some() || self.next_id != expected_id {
            return Err(DamageOccurrenceError::InvalidEvent);
        }
        Ok(rebuilt)
    }

    fn allocate(&mut self) -> Result<DamageOccurrenceId, DamageOccurrenceError> {
        if self.entries.len() >= usize::from(u16::MAX) {
            return Err(DamageOccurrenceError::Capacity);
        }
        let id = DamageOccurrenceId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(DamageOccurrenceError::Capacity)?;
        Ok(id)
    }

    /// Record an already-authorized static replacement and double exactly once.
    /// Applicability and the affected player's authority are checked by the
    /// caller against current rules before invoking this atomic operation.
    pub(crate) fn double_once(
        &mut self,
        id: DamageOccurrenceId,
        key: DamageReplacementKey,
    ) -> Result<(), DamageOccurrenceError> {
        if !self.is_valid() {
            return Err(DamageOccurrenceError::InvalidEvent);
        }
        let entry = self
            .entries
            .get_mut(&id)
            .ok_or(DamageOccurrenceError::InvalidOccurrence)?;
        if entry.consumed.contains(&key) {
            return Err(DamageOccurrenceError::AlreadyConsumed);
        }
        if entry.consumed.len() >= usize::from(u16::MAX) {
            return Err(DamageOccurrenceError::Capacity);
        }
        let [recipient] = entry.assignment.recipients.as_mut_slice() else {
            return Err(DamageOccurrenceError::InvalidEvent);
        };
        let value = amount(recipient);
        if value <= 0 {
            return Err(DamageOccurrenceError::InvalidAmount);
        }
        let doubled = value
            .checked_mul(2)
            .ok_or(DamageOccurrenceError::InvalidAmount)?;
        set_amount(recipient, doubled);
        entry.consumed.insert(key);
        Ok(())
    }
}

fn amount(recipient: &DamageRecipient) -> i64 {
    match recipient {
        DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => {
            amount.get()
        }
    }
}
fn set_amount(recipient: &mut DamageRecipient, value: i64) {
    match recipient {
        DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => {
            *amount = GameInt::new(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{GameInstanceId, ObjectReference};
    use vizier_core::PlayerId;

    fn player(player: u32, value: i64) -> DamageRecipient {
        DamageRecipient::Player {
            game: GameInstanceId::from_index(1),
            player: PlayerId(player),
            amount: GameInt::new(value),
        }
    }
    fn event() -> DamageEvent {
        let hit = DamageSourceAssignment {
            source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![player(2, 3), player(2, 3)],
            exceptions: crate::state::DamageExceptions::default(),
        };
        DamageEvent {
            assignments: vec![hit],
            prevention: vec![],
            results: vec![],
        }
    }
    fn key(slot: u32) -> DamageReplacementKey {
        DamageReplacementKey {
            source: ObjectId::from_parts(slot, 1),
            program: ProgramId::from_index(4),
        }
    }
    #[test]
    fn duplicate_hits_keep_independent_applied_keys() {
        let mut ledger = DamageOccurrenceLedger::from_event(&event()).unwrap();
        let first = DamageOccurrenceId(1);
        let second = DamageOccurrenceId(2);
        let effect = key(7);
        ledger.double_once(first, effect).unwrap();
        let before = ledger.clone();
        assert_eq!(
            ledger.double_once(first, effect),
            Err(DamageOccurrenceError::AlreadyConsumed)
        );
        assert_eq!(ledger, before);
        assert_eq!(amount(&ledger.entries[&second].assignment.recipients[0]), 3);
        ledger.double_once(second, effect).unwrap();
        assert_eq!(amount(&ledger.entries[&second].assignment.recipients[0]), 6);
        ledger.double_once(first, key(8)).unwrap();
        assert_eq!(amount(&ledger.entries[&first].assignment.recipients[0]), 12);
    }

    #[test]
    fn unredirected_projection_preserves_grouping_and_rejects_forged_progress() {
        let original = event();
        let mut ledger = DamageOccurrenceLedger::from_event(&original).unwrap();
        assert_eq!(
            ledger.materialize_unredirected(&original).unwrap(),
            original
        );
        ledger.double_once(DamageOccurrenceId(1), key(7)).unwrap();
        let projected = ledger.materialize_unredirected(&original).unwrap();
        assert_eq!(projected.assignments.len(), 1);
        assert_eq!(amount(&projected.assignments[0].recipients[0]), 6);
        assert_eq!(amount(&projected.assignments[0].recipients[1]), 3);
        let mut forged = ledger.clone();
        set_amount(
            &mut forged
                .entries
                .get_mut(&DamageOccurrenceId(1))
                .unwrap()
                .assignment
                .recipients[0],
            7,
        );
        assert_eq!(
            forged.materialize_unredirected(&original),
            Err(DamageOccurrenceError::InvalidEvent)
        );
    }

    #[test]
    fn malformed_transitions_and_overflow_do_not_mutate_the_ledger() {
        let mut ledger = DamageOccurrenceLedger::from_event(&event()).unwrap();
        assert_eq!(
            ledger.double_once(DamageOccurrenceId(99), key(7)),
            Err(DamageOccurrenceError::InvalidOccurrence)
        );
        set_amount(
            &mut ledger
                .entries
                .get_mut(&DamageOccurrenceId(1))
                .unwrap()
                .assignment
                .recipients[0],
            i64::MAX,
        );
        let before = ledger.clone();
        assert_eq!(
            ledger.double_once(DamageOccurrenceId(1), key(7)),
            Err(DamageOccurrenceError::InvalidAmount)
        );
        assert_eq!(ledger, before, "overflow cannot consume the replacement");
        let mut invalid = event();
        set_amount(&mut invalid.assignments[0].recipients[0], -1);
        assert_eq!(
            DamageOccurrenceLedger::from_event(&invalid),
            Err(DamageOccurrenceError::InvalidAmount)
        );
        let mut forged = DamageOccurrenceLedger::from_event(&event()).unwrap();
        forged.next_id = 1;
        assert!(!forged.is_valid());
        let before = forged.clone();
        assert_eq!(
            forged.double_once(DamageOccurrenceId(1), key(7)),
            Err(DamageOccurrenceError::InvalidEvent)
        );
        assert_eq!(
            forged, before,
            "forged identity allocator is refused without mutation"
        );
        let mut zero = event();
        set_amount(&mut zero.assignments[0].recipients[0], 0);
        let mut zero = DamageOccurrenceLedger::from_event(&zero).unwrap();
        let before = zero.clone();
        assert_eq!(
            zero.double_once(DamageOccurrenceId(1), key(7)),
            Err(DamageOccurrenceError::InvalidAmount)
        );
        assert_eq!(
            zero, before,
            "a zero occurrence cannot consume a replacement"
        );
    }
}
