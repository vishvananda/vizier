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

/// A private speculative view of the hand after a mana payment's already
/// planned source costs.  Its object IDs belong to `state`, including any new
/// incarnation moved to the hand by that prefix.
pub(in crate::game) struct PostManaHand {
    pub(in crate::game) state: crate::state::MagicState,
    pub(in crate::game) cards: Vec<vizier_core::ObjectId>,
}

impl MagicEngine {
    /// Stage the same ordered source prefix used by the transaction reducer.
    /// This never mutates the live state or commits the prospective payment.
    pub(in crate::game) fn post_mana_hand(
        &self,
        player: vizier_core::PlayerId,
        sources: &ManaSourcePaymentPlan,
    ) -> Result<PostManaHand, EngineFault> {
        self.post_mana_cards(player, sources, crate::state::ZoneKind::Hand)
    }

    /// `post_mana_hand` for any zone of one player, in the order of the zone.
    pub(in crate::game) fn post_mana_cards(
        &self,
        player: vizier_core::PlayerId,
        sources: &ManaSourcePaymentPlan,
        zone: crate::state::ZoneKind,
    ) -> Result<PostManaHand, EngineFault> {
        // An effect-caused discard can need an owner placement decision. The
        // caller must arrange that continuation before asking for this view.
        if sources.zone_change_batches.iter().flatten().any(|request| {
            request.reason
                == crate::state::ZoneMoveReason::Discard(crate::state::DiscardCause::Effect)
        }) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut sources = sources.clone();
        let payment_prefix = sources.take_payment_prefix();
        let mut state = self.state.clone();
        {
            let mut transaction = crate::state::EventTransaction::new_production(
                &mut state,
                super::super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            );
            self.stage_payment_quote(
                &mut transaction,
                super::super::command::BoundaryPlan {
                    payment_prefix,
                    before: sources.mutations,
                    zone_change_batches: sources.zone_change_batches,
                    ..Default::default()
                },
            )?;
            transaction.persist_slice();
        }
        let query = self.query_environment().query(&state);
        query.player(player).ok_or(EngineFault::AbilityDefinition)?;
        let hand = query.location(zone, Some(player));
        let cards = query.objects_in(hand).to_vec();
        Ok(PostManaHand { state, cards })
    }
}

#[cfg(test)]
#[path = "payment_source_hand_tests.rs"]
mod hand_tests;
