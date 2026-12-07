//! Paid mana remembers the exact source incarnation after cost zone changes.
use super::{
    super::{EngineFault, MagicEngine},
    ManaSourcePaymentPlan,
};
use crate::state::{LastKnownId, ObjectReference, PaymentRecord, RulesSource};

impl ManaSourcePaymentPlan {
    pub(in crate::game) fn preceding_zone_changes_and_captures(&self) -> usize {
        self.zone_change_batches.iter().map(Vec::len).sum::<usize>()
            + usize::from(self.forecast_source.is_some())
    }
}

impl MagicEngine {
    pub(in crate::game) fn retain_paid_mana_sources(
        &self,
        payment: &mut PaymentRecord,
        plan: &ManaSourcePaymentPlan,
    ) -> Result<(), EngineFault> {
        // The same production move order assigns the additional-cost snapshots.
        // Bind the old incarnation, never its component's live successor.
        let captures = usize::from(plan.forecast_source.is_some());
        for (offset, request) in plan.zone_change_batches.iter().flatten().enumerate() {
            let index = self
                .state
                .last_known
                .len()
                .checked_add(captures + offset)
                .and_then(|index| u32::try_from(index).ok())
                .ok_or(EngineFault::ZoneChange)?;
            for entry in &mut payment.payments {
                if entry.source == RulesSource::Object(ObjectReference::Live(request.object)) {
                    entry.source = RulesSource::Object(ObjectReference::LastKnown(
                        LastKnownId::from_index(index),
                    ));
                }
            }
        }
        Ok(())
    }
}
