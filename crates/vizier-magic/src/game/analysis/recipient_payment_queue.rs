//! Bounded payment prefixes ordered by production-reported unpaid mana.
//! Ordering is a search preference; no source order is declared equivalent.
use super::{PaymentPosition, SimulationAction, SimulationError};
use crate::game::PaymentPart;

pub(super) struct Entry {
    unpaid: i64,
    pub(super) life: u64,
    pub(super) position: PaymentPosition,
    pub(super) steps: Vec<SimulationAction>,
    pub(super) parts: Vec<PaymentPart>,
}

pub(super) struct PaymentQueue(Vec<Entry>);

impl PaymentQueue {
    pub(super) fn new() -> Self {
        Self(Vec::new())
    }

    /// Return false whenever the bounded frontier discards a candidate.
    pub(super) fn push(
        &mut self,
        position: PaymentPosition,
        steps: Vec<SimulationAction>,
        parts: Vec<PaymentPart>,
    ) -> Result<bool, SimulationError> {
        let (_, remaining, life) = position
            .engine()
            .pending_payment_quote()
            .ok_or(SimulationError::InvalidAction)?;
        let unpaid = remaining
            .into_iter()
            .map(crate::game::payment_requirement::requirement_amount)
            .fold(0i64, |sum, amount| sum.saturating_add(amount.get().max(0)));
        self.0.push(Entry {
            unpaid,
            life,
            position,
            steps,
            parts,
        });
        // Prefer progress toward payment, then fewer parts. Stable sorting
        // retains production order among ties; it does not merge permutations.
        self.0
            .sort_by_key(|entry| (entry.unpaid, entry.steps.len()));
        let complete = self.0.len() <= 64;
        self.0.truncate(64);
        Ok(complete)
    }

    pub(super) fn pop(&mut self) -> Option<Entry> {
        if self.0.is_empty() {
            return None;
        }
        Some(self.0.remove(0))
    }
}
