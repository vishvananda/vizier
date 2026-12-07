//! One-view history admission. Committed evidence survives replacement;
//! a pending prefix is a disposable child fold, never the next committed base.
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::recipient::history::{
    HistoryBatch, HistoryCheckpoint, HistoryError, HistoryReconciliation, MAX_HISTORY_RECORDS,
    RulesHistoryFold,
};
use crate::recipient::{ObservationCursor, ObservationHeader, Position, StreamScope};
use crate::{
    HistorySourceError, PlayerView, PlayerViewDecisionScope, RecipientCheckpointError,
    RecipientHistoryRebind, SemanticHistoryFact,
};
use vizier_core::{ClientCommandId, EventSeq, Hash256, StateRevision};

pub const MAX_PLAYER_VIEW_HISTORY_BATCHES: usize = 64;

/// Public transport and choice scope. No private journal/work counter enters it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerViewHistoryBoundary {
    pub stream: StreamScope,
    pub projection_epoch: u64,
    pub delivery: u64,
    pub revision: StateRevision,
    pub projected_event: EventSeq,
    pub decision: Option<PlayerViewDecisionScope>,
    pub decision_parent: Option<ClientCommandId>,
}

impl PlayerViewHistoryBoundary {
    #[must_use]
    pub fn from_view(view: &PlayerView, delivery: u64) -> Self {
        Self {
            stream: view.recipient().knowledge().cursor().record().scope,
            projection_epoch: view.projection_epoch(),
            delivery,
            revision: view.view().revision,
            projected_event: view.view().projected_event,
            decision: view.decision_scope(),
            decision_parent: view.decision_parent(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerViewHistoryBatch {
    pub header: ObservationHeader,
    pub batch: HistoryBatch,
}

/// Recipient-permitted source input. The authenticated producer owns the truth
/// of a bootstrap checkpoint and disclosure of the event-time primitives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerViewHistoryEvidence {
    pub bootstrap: Option<HistoryCheckpoint>,
    pub committed: Vec<PlayerViewHistoryBatch>,
    pub pending: Option<PlayerViewHistoryBatch>,
    pub object_coin_receipt: Option<crate::ObjectCoinReceipt>,
    pub called_coin_receipt: Option<crate::CalledCoinReceipt>,
    pub library_mill_receipt: Option<crate::LibraryMillReceipt>,
    pub milled_selection_receipt: Option<crate::MilledSelectionReceipt>,
}

/// Explicit summaries reconcile against covered evidence; omitted summaries
/// require complete primitive coverage before supplying an actionable graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerViewHistorySummary {
    Explicit,
    Recover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerViewHistoryError {
    Scope,
    Delivery,
    Bound,
    MissingBaseline,
    CheckpointConflict,
    Pending,
    SummaryPresent,
    History(HistoryError),
    Source(HistorySourceError),
    Checkpoint(RecipientCheckpointError),
}

/// Admitted evidence and lookup-only bindings for exactly one containing view.
/// Clones share the source input and unchanged fold maps; no transcript walk
/// or presentation export is needed to recover a compact summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedPlayerViewHistory {
    boundary: PlayerViewHistoryBoundary,
    evidence: Arc<PlayerViewHistoryEvidence>,
    summary: PlayerViewHistorySummary,
    committed: RulesHistoryFold,
    effective: RulesHistoryFold,
    rebind: RecipientHistoryRebind,
    reconciliation: HistoryReconciliation,
    object_coin_receipt: Option<crate::AdmittedObjectCoinReceipt>,
    called_coin_receipt: Option<crate::AdmittedCalledCoinReceipt>,
    library_mill_receipt: Option<crate::AdmittedLibraryMillReceipt>,
    milled_selection_receipt: Option<crate::AdmittedMilledSelectionReceipt>,
}

impl AdmittedPlayerViewHistory {
    #[must_use]
    pub const fn boundary(&self) -> PlayerViewHistoryBoundary {
        self.boundary
    }
    #[must_use]
    pub fn evidence(&self) -> &PlayerViewHistoryEvidence {
        &self.evidence
    }
    #[must_use]
    pub const fn summary(&self) -> PlayerViewHistorySummary {
        self.summary
    }
    #[must_use]
    pub const fn committed(&self) -> &RulesHistoryFold {
        &self.committed
    }
    #[must_use]
    pub const fn effective(&self) -> &RulesHistoryFold {
        &self.effective
    }
    #[must_use]
    pub const fn rebind(&self) -> &RecipientHistoryRebind {
        &self.rebind
    }
    #[must_use]
    pub const fn reconciliation(&self) -> HistoryReconciliation {
        self.reconciliation
    }

    #[must_use]
    pub const fn library_mill_receipt(&self) -> Option<crate::AdmittedLibraryMillReceipt> {
        self.library_mill_receipt
    }

    #[must_use]
    pub const fn milled_selection_receipt(&self) -> Option<&crate::AdmittedMilledSelectionReceipt> {
        self.milled_selection_receipt.as_ref()
    }

    #[must_use]
    pub const fn object_coin_receipt(&self) -> Option<&crate::AdmittedObjectCoinReceipt> {
        self.object_coin_receipt.as_ref()
    }

    #[must_use]
    pub const fn called_coin_receipt(&self) -> Option<&crate::AdmittedCalledCoinReceipt> {
        self.called_coin_receipt.as_ref()
    }

    /// Recover facts only while the caller retains this exact issued view.
    /// # Errors
    /// Rejects replacement deliveries/choices and incomplete primitive coverage.
    pub fn recover(
        &self,
        boundary: PlayerViewHistoryBoundary,
    ) -> Result<Vec<SemanticHistoryFact>, PlayerViewHistoryError> {
        if boundary != self.boundary {
            return Err(PlayerViewHistoryError::Scope);
        }
        self.rebind
            .from_fold(&self.effective)
            .map_err(PlayerViewHistoryError::Source)
    }
}

/// One recipient connection's history owner. Reconnect/epoch changes start a
/// new owner with a trusted checkpoint or an explicit incomplete baseline.
#[derive(Debug, PartialEq, Eq)]
pub struct PlayerViewHistorySession {
    stream: StreamScope,
    projection_epoch: u64,
    last_delivery: u64,
    committed: Option<RulesHistoryFold>,
    admitted: Option<AdmittedPlayerViewHistory>,
}

/// Inspect the recovered view and validate consumer inputs before committing.
/// Dropping this guard rejects the candidate without advancing its owner.
#[must_use = "Commit only after consumer validation; dropping rejects the candidate"]
#[derive(Debug)]
pub struct PreparedPlayerViewHistory<'owner> {
    owner: &'owner mut PlayerViewHistorySession,
    view: PlayerView,
    admission: AdmittedPlayerViewHistory,
}

impl PreparedPlayerViewHistory<'_> {
    #[must_use]
    pub const fn view(&self) -> &PlayerView {
        &self.view
    }

    /// Install the validated candidate and its history together. The consumer
    /// must complete its own checks before calling this infallible operation.
    #[must_use]
    pub fn commit(self) -> PlayerView {
        self.owner.committed = Some(self.admission.committed.clone());
        self.owner.last_delivery = self.admission.boundary.delivery;
        self.owner.admitted = Some(self.admission);
        self.view
    }
}

impl PlayerViewHistorySession {
    /// # Errors
    /// Rejects invalid stream scope or a zero identity epoch.
    pub fn new(stream: StreamScope, projection_epoch: u64) -> Result<Self, PlayerViewHistoryError> {
        if projection_epoch == 0 || stream.recipient.0 == 0 {
            return Err(PlayerViewHistoryError::Scope);
        }
        ObservationCursor::new(
            stream,
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .map_err(|error| PlayerViewHistoryError::History(HistoryError::Cursor(error)))?;
        Ok(Self {
            stream,
            projection_epoch,
            last_delivery: 0,
            committed: None,
            admitted: None,
        })
    }

    #[must_use]
    pub const fn committed(&self) -> Option<&RulesHistoryFold> {
        self.committed.as_ref()
    }
    #[must_use]
    pub const fn admitted(&self) -> Option<&AdmittedPlayerViewHistory> {
        self.admitted.as_ref()
    }
    #[must_use]
    pub const fn last_delivery(&self) -> u64 {
        self.last_delivery
    }

    /// Revoke the current view on a transport gap/disconnect. The committed
    /// fold remains a cited old checkpoint, not admission for a newer view.
    pub fn revoke(&mut self) {
        self.admitted = None;
    }

    /// Admit the view and evidence together under the transport's actual issued
    /// delivery. Each pending prefix starts from committed history, including
    /// choice-only redelivery. A committed tail never uses the old overlay.
    /// # Errors
    /// Rejects stale/foreign boundaries, invalid evidence, summary disagreement
    /// and incomplete recovery. Failure revokes view admission but preserves the
    /// committed fold and last successful delivery.
    pub fn admit(
        &mut self,
        view: PlayerView,
        delivery: u64,
        boundary: PlayerViewHistoryBoundary,
        evidence: PlayerViewHistoryEvidence,
        summary: PlayerViewHistorySummary,
    ) -> Result<PlayerView, PlayerViewHistoryError> {
        self.prepare(view, delivery, boundary, evidence, summary)
            .map(PreparedPlayerViewHistory::commit)
    }

    /// Stage a containing view for additional consumer validation. Committed
    /// history and delivery stay unchanged until the guard commits. Do not
    /// publish the candidate from `view()` before completing those checks.
    /// # Errors
    /// Rejects the same invalid evidence and boundaries as `admit`. Rejection
    /// or dropping the guard revokes current admission but retains history.
    pub fn prepare(
        &mut self,
        view: PlayerView,
        delivery: u64,
        boundary: PlayerViewHistoryBoundary,
        evidence: PlayerViewHistoryEvidence,
        summary: PlayerViewHistorySummary,
    ) -> Result<PreparedPlayerViewHistory<'_>, PlayerViewHistoryError> {
        self.revoke();
        let (view, admission) = self.stage(view, delivery, boundary, evidence, summary)?;
        Ok(PreparedPlayerViewHistory {
            owner: self,
            view,
            admission,
        })
    }

    fn stage(
        &self,
        mut view: PlayerView,
        delivery: u64,
        boundary: PlayerViewHistoryBoundary,
        mut evidence: PlayerViewHistoryEvidence,
        summary: PlayerViewHistorySummary,
    ) -> Result<(PlayerView, AdmittedPlayerViewHistory), PlayerViewHistoryError> {
        if delivery == 0 || delivery <= self.last_delivery {
            return Err(PlayerViewHistoryError::Delivery);
        }
        if boundary != PlayerViewHistoryBoundary::from_view(&view, delivery)
            || boundary.stream != self.stream
            || boundary.projection_epoch != self.projection_epoch
        {
            return Err(PlayerViewHistoryError::Scope);
        }
        if let Some(produced) = view.take_native_object_coin_receipt() {
            if evidence
                .object_coin_receipt
                .as_ref()
                .is_some_and(|given| *given != produced)
            {
                return Err(PlayerViewHistoryError::Pending);
            }
            evidence.object_coin_receipt = Some(produced);
        }
        if let Some(produced) = view.take_native_called_coin_receipt() {
            if evidence
                .called_coin_receipt
                .as_ref()
                .is_some_and(|given| *given != produced)
            {
                return Err(PlayerViewHistoryError::Pending);
            }
            evidence.called_coin_receipt = Some(produced);
        }
        if let Some(produced) = view.take_native_library_mill_receipt() {
            if evidence
                .library_mill_receipt
                .is_some_and(|given| given != produced)
            {
                return Err(PlayerViewHistoryError::Pending);
            }
            evidence.library_mill_receipt = Some(produced);
        }
        if let Some(produced) = view.take_native_milled_selection_receipt() {
            if evidence
                .milled_selection_receipt
                .as_ref()
                .is_some_and(|given| *given != produced)
            {
                return Err(PlayerViewHistoryError::Pending);
            }
            evidence.milled_selection_receipt = Some(produced);
        }
        validate_bounds(&evidence)?;
        let committed = self.stage_committed(&evidence)?;
        check_fold(&view, &committed)?;
        let mut effective = committed.clone();
        if let Some(pending) = &evidence.pending {
            if !view.recipient().graph().pending {
                return Err(PlayerViewHistoryError::Pending);
            }
            // Unlike committed redelivery, an overlay must extend the current
            // committed head; an already committed receipt is not a prefix.
            if pending.header.previous != committed.cursor().record().head {
                return Err(PlayerViewHistoryError::Pending);
            }
            effective
                .apply_batch(pending.header, &pending.batch)
                .map_err(PlayerViewHistoryError::History)?;
        }
        let rebind = view
            .history_rebind()
            .ok_or(PlayerViewHistoryError::Source(
                HistorySourceError::UnknownBinding,
            ))?
            .clone();
        if rebind.position() != effective.position() {
            return Err(PlayerViewHistoryError::Source(HistorySourceError::Position));
        }
        let baseline = effective
            .baseline_at(effective.position(), rebind.flow())
            .ok_or(PlayerViewHistoryError::Source(
                HistorySourceError::UnsupportedFlow,
            ))?;
        if rebind.stream_turn(view.recipient().graph().history.current_turn) != Some(baseline.turn)
        {
            return Err(PlayerViewHistoryError::Source(
                HistorySourceError::UnknownBinding,
            ));
        }
        let (reconciliation, recovered) = reconcile(&view, &effective, &rebind, summary)?;
        let called_coin_receipt = super::player_view_called_coin_receipt::admit(
            &view,
            evidence.called_coin_receipt.as_ref(),
        )?;
        let object_coin_receipt = super::player_view_object_coin_receipt::admit(
            &view,
            evidence.object_coin_receipt.as_ref(),
        )?;
        let library_mill_receipt =
            super::player_view_library_mill_receipt::admit(&view, evidence.library_mill_receipt)?;
        let milled_selection_receipt = super::player_view_milled_selection_receipt::admit(
            &view,
            evidence.milled_selection_receipt.as_ref(),
        )?;
        let admitted = AdmittedPlayerViewHistory {
            boundary,
            evidence: Arc::new(evidence),
            summary,
            committed: committed.clone(),
            effective,
            rebind,
            reconciliation,
            object_coin_receipt,
            called_coin_receipt,
            library_mill_receipt,
            milled_selection_receipt,
        };
        let view = view.install_history_admission(admitted.clone(), recovered)?;
        Ok((view, admitted))
    }

    fn stage_committed(
        &self,
        evidence: &PlayerViewHistoryEvidence,
    ) -> Result<RulesHistoryFold, PlayerViewHistoryError> {
        let mut committed = match &evidence.bootstrap {
            Some(checkpoint) => {
                let restored = RulesHistoryFold::restore(checkpoint.clone())
                    .map_err(PlayerViewHistoryError::History)?;
                if let Some(previous) = &self.committed {
                    let head = restored.cursor().record().head;
                    let old = previous.cursor().record().head;
                    if head.sequence < old.sequence
                        || (head.sequence == old.sequence && restored != *previous)
                    {
                        return Err(PlayerViewHistoryError::CheckpointConflict);
                    }
                }
                restored
            }
            None => self
                .committed
                .clone()
                .ok_or(PlayerViewHistoryError::MissingBaseline)?,
        };
        if committed.cursor().record().scope != self.stream
            || committed.position().projection_epoch != self.projection_epoch
        {
            return Err(PlayerViewHistoryError::Scope);
        }
        for delivery in &evidence.committed {
            committed
                .apply_batch(delivery.header, &delivery.batch)
                .map_err(PlayerViewHistoryError::History)?;
        }
        Ok(committed)
    }
}

fn check_fold(view: &PlayerView, fold: &RulesHistoryFold) -> Result<(), PlayerViewHistoryError> {
    if fold.players().iter().copied().collect::<BTreeSet<_>>()
        != view
            .recipient()
            .graph()
            .players
            .iter()
            .map(|row| row.id)
            .collect()
    {
        return Err(PlayerViewHistoryError::Scope);
    }
    Ok(())
}

fn validate_bounds(evidence: &PlayerViewHistoryEvidence) -> Result<(), PlayerViewHistoryError> {
    if evidence.committed.len() + usize::from(evidence.pending.is_some())
        > MAX_PLAYER_VIEW_HISTORY_BATCHES
    {
        return Err(PlayerViewHistoryError::Bound);
    }
    if let Some(checkpoint) = &evidence.bootstrap {
        RulesHistoryFold::validate_checkpoint(checkpoint)
            .map_err(PlayerViewHistoryError::History)?;
    }
    let mut records = 0;
    let mut nested = 0;
    for delivery in evidence.committed.iter().chain(evidence.pending.iter()) {
        nested += delivery
            .batch
            .evidence_units()
            .map_err(PlayerViewHistoryError::History)?;
        records += delivery.batch.records.len();
        if records > MAX_HISTORY_RECORDS || nested > MAX_HISTORY_RECORDS {
            return Err(PlayerViewHistoryError::Bound);
        }
    }
    Ok(())
}

fn reconcile(
    view: &PlayerView,
    effective: &RulesHistoryFold,
    rebind: &RecipientHistoryRebind,
    summary: PlayerViewHistorySummary,
) -> Result<(HistoryReconciliation, Option<Vec<SemanticHistoryFact>>), PlayerViewHistoryError> {
    match summary {
        PlayerViewHistorySummary::Explicit => {
            let facts = rebind
                .to_stream(&view.recipient().graph().rules_history)
                .map_err(PlayerViewHistoryError::Source)?;
            let result = effective
                .reconcile(effective.position(), rebind.flow(), &facts)
                .map_err(PlayerViewHistoryError::History)?;
            Ok((result, None))
        }
        PlayerViewHistorySummary::Recover => {
            if !view.recipient().graph().rules_history.is_empty() {
                return Err(PlayerViewHistoryError::SummaryPresent);
            }
            Ok((
                HistoryReconciliation::Complete,
                Some(
                    rebind
                        .from_fold(effective)
                        .map_err(PlayerViewHistoryError::Source)?,
                ),
            ))
        }
    }
}
