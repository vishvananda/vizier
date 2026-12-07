//! Trusted connection source: retain a compact replay state and capture only
//! the next committed tail. Bootstrap truth is supplied by the native owner.

use std::collections::BTreeSet;

use super::{
    HistorySourceError, MagicEngine, PlayerViewHistoryBatch, RecipientHistoryBindings,
    ViewerProjection,
};
use crate::recipient::ObservationHeader;
use crate::recipient::history::{MAX_HISTORY_RECORDS, RulesHistoryFold};

/// One recipient connection's native history source. Never serialize this
/// owner or clone it into a bot rollout. Clones stage publication atomically;
/// the replay state contains no journal, idempotency table or pending work.
#[derive(Clone)]
pub struct RecipientHistoryPublisher {
    replay: MagicEngine,
    bindings: RecipientHistoryBindings,
    fold: RulesHistoryFold,
}

#[cfg(test)]
#[path = "recipient_history_publisher_tests.rs"]
mod tests;

impl RecipientHistoryPublisher {
    /// Bootstrap a fresh recipient namespace from trusted authoritative compact
    /// state. This is a checkpoint constructor, not history reconstruction or
    /// authentication of an external snapshot. No journal replay or UI export
    /// supplies its summary. The containing view must still reconcile it.
    /// # Errors
    /// Rejects invalid scope/purpose, bounds or unavailable required references.
    /// Failure leaves the projection unchanged.
    pub fn from_native_checkpoint(
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
    ) -> Result<Self, HistorySourceError> {
        if projection.purpose() != super::ProjectionPurpose::PlayerView {
            return Err(HistorySourceError::Scope);
        }
        let mut staged = projection.clone();
        let (bindings, fold) = RecipientHistoryBindings::native_checkpoint(engine, &mut staged)?;
        let source = Self::new(engine, &staged, bindings, fold)?;
        *projection = staged;
        Ok(source)
    }

    /// Retain an independently established, recipient-permitted checkpoint and
    /// its exact native source bindings/projection at this committed position.
    /// This trusted constructor does not infer an empty baseline from a board
    /// or prove that a supplied summary was reconstructed from primitives.
    /// The containing view must reconcile it before publication.
    /// # Errors
    /// Rejects foreign scope/epoch, participants or structurally invalid folds.
    pub fn new(
        engine: &MagicEngine,
        projection: &ViewerProjection,
        bindings: RecipientHistoryBindings,
        fold: RulesHistoryFold,
    ) -> Result<Self, HistorySourceError> {
        if projection.purpose() != super::ProjectionPurpose::PlayerView {
            return Err(HistorySourceError::Scope);
        }
        bindings.check_scope(engine, projection)?;
        bindings.check_position(fold.position())?;
        RulesHistoryFold::validate_checkpoint(&fold.checkpoint())
            .map_err(|_| HistorySourceError::Coverage)?;
        if fold.players().iter().copied().collect::<BTreeSet<_>>()
            != engine.active_game().players.keys().copied().collect()
        {
            return Err(HistorySourceError::Scope);
        }
        Ok(Self {
            replay: super::recipient_history_capture::capture_engine(engine),
            bindings,
            fold,
        })
    }

    #[must_use]
    pub const fn bindings(&self) -> &RecipientHistoryBindings {
        &self.bindings
    }

    #[must_use]
    pub const fn fold(&self) -> &RulesHistoryFold {
        &self.fold
    }

    /// Capture the next bounded committed tail, not private boundary work.
    /// A binary lookup skips the old journal; retained batches must include
    /// every revision since this owner. Capture/hash validation and folding
    /// finish before installing either source state or recipient handles.
    /// # Errors
    /// Rejects gaps, rollback, bounds, disclosure/epoch changes or bad replay.
    /// Reconnect, compaction gaps and identity rotation need a fresh owner and
    /// a separately established checkpoint, never an implicit empty reset.
    pub fn capture_to(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
    ) -> Result<Vec<PlayerViewHistoryBatch>, HistorySourceError> {
        self.bindings.check_scope(engine, projection)?;
        let index = engine
            .batches()
            .partition_point(|batch| batch.revision <= self.replay.state.revision);
        let tail = &engine.batches()[index..];
        if tail.len() > super::player_view_history_session::MAX_PLAYER_VIEW_HISTORY_BATCHES {
            return Err(HistorySourceError::Bound);
        }
        let mut staged = self.clone();
        let mut staged_projection = projection.clone();
        // A committed concealment invalidates this owner before any transient
        // replay evidence can be bound to its old recipient handles.
        staged_projection.begin_projection(engine.hidden_identity_epochs());
        staged.bindings.check_scope(engine, &staged_projection)?;
        let mut receipts = Vec::with_capacity(tail.len());
        let mut units = 0;
        let mut records = 0;
        for batch in tail {
            let (replay, captured) = staged.bindings.capture_and_advance(
                &staged.replay,
                &mut staged_projection,
                batch,
            )?;
            units += captured
                .evidence_units()
                .map_err(|_| HistorySourceError::Bound)?;
            records += captured.records.len();
            if units > MAX_HISTORY_RECORDS || records > MAX_HISTORY_RECORDS {
                return Err(HistorySourceError::Bound);
            }
            staged.replay = replay;
            // Recipient history counts disclosed evidence, not native commands.
            // Choice-only/empty private transactions cannot advance its cursor.
            if captured.records.is_empty() {
                continue;
            }
            let cursor = staged.fold.cursor().record();
            let header = ObservationHeader::for_payload(cursor.scope, cursor.head, &captured)
                .map_err(|_| HistorySourceError::Position)?;
            staged
                .fold
                .apply_batch(header, &captured)
                .map_err(|_| HistorySourceError::Coverage)?;
            receipts.push(PlayerViewHistoryBatch {
                header,
                batch: captured,
            });
        }
        if staged.replay.state.revision != engine.state.revision
            || staged.replay.state.next_event != engine.state.next_event
            || staged.replay.state.event_chain_hash != engine.state.event_chain_hash
        {
            return Err(HistorySourceError::Position);
        }
        // Even a choice-only redelivery must not reuse an epoch after concealment.
        staged_projection.begin_projection(engine.hidden_identity_epochs());
        staged.bindings.check_scope(engine, &staged_projection)?;
        *self = staged;
        *projection = staged_projection;
        Ok(receipts)
    }
}
