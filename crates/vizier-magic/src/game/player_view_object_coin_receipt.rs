//! Temporary proof for a choice that follows one complete public coin batch.

use std::collections::BTreeSet;

use vizier_core::PlayerId;

use crate::game::resolution_evaluation::object_coins;
use crate::state::MagicEventKind;
use crate::{AnalysisHandle, MagicEngine, PlayerView, PlayerViewHistoryError, ViewerProjection};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectCoinReceipt {
    pub stack_object: AnalysisHandle,
    pub player: PlayerId,
    pub flips: Vec<ObjectCoinReceiptRow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectCoinReceiptRow {
    pub object: AnalysisHandle,
    pub heads: bool,
}

/// A verified receipt can only be obtained by admitting the exact delivered
/// view. Raw graph bytes never construct it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedObjectCoinReceipt {
    row: ObjectCoinReceipt,
}

impl AdmittedObjectCoinReceipt {
    #[must_use]
    pub(crate) const fn receipt(&self) -> &ObjectCoinReceipt {
        &self.row
    }
}

pub(super) fn admit(
    view: &PlayerView,
    receipt: Option<&ObjectCoinReceipt>,
) -> Result<Option<AdmittedObjectCoinReceipt>, PlayerViewHistoryError> {
    let graph = view.recipient().graph();
    let choice = graph.pending_destruction_protection.as_ref();
    let count = choice.and_then(|choice| choice.coin_flip_count);
    let (Some(count), Some(receipt), Some(choice)) = (count, receipt, choice) else {
        return if count.is_none() && receipt.is_none() {
            Ok(None)
        } else {
            Err(PlayerViewHistoryError::Pending)
        };
    };
    if count == 0
        || count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || receipt.flips.len() != usize::from(count)
    {
        return Err(PlayerViewHistoryError::Bound);
    }
    let visible = graph
        .battlefield
        .iter()
        .map(|object| object.handle)
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    if !graph.pending
        || view
            .decision_scope()
            .is_none_or(|scope| scope.subject != choice.decision_player)
        || choice.stack_object != Some(receipt.stack_object)
        || !graph
            .players
            .iter()
            .any(|player| player.id == receipt.player)
        || !receipt
            .flips
            .iter()
            .any(|flip| flip.object == choice.target && !flip.heads)
        || receipt
            .flips
            .iter()
            .any(|flip| !visible.contains(&flip.object) || !seen.insert(flip.object))
    {
        return Err(PlayerViewHistoryError::Pending);
    }
    Ok(Some(AdmittedObjectCoinReceipt {
        row: receipt.clone(),
    }))
}

impl MagicEngine {
    /// Emit the completed public coin prefix for the active destruction choice.
    /// The evidence contains the settled faces and public handles only.
    ///
    /// # Errors
    /// Rejects an obsolete or unrelated view and incomplete settled provenance.
    pub(in crate::game) fn object_coin_receipt(
        &self,
        view: &PlayerView,
        projection: &ViewerProjection,
    ) -> Result<Option<ObjectCoinReceipt>, PlayerViewHistoryError> {
        let invalid = PlayerViewHistoryError::Pending;
        let Some(choice) = view
            .recipient()
            .graph()
            .pending_destruction_protection
            .as_ref()
        else {
            return Ok(None);
        };
        let Some(count) = choice.coin_flip_count else {
            return Ok(None);
        };
        if view.view().revision != self.state.revision
            || view.view().viewer != projection.viewer()
            || view.projection_epoch() != projection.epoch()
        {
            return Err(invalid);
        }
        let cursor = self.in_flight.as_ref().ok_or(invalid)?;
        let source = cursor.subject.object_opt().ok_or(invalid)?;
        let bind = |object| {
            projection
                .issued_handle(object)
                .map(AnalysisHandle)
                .ok_or(invalid)
        };
        let stack_object = bind(source)?;
        if choice.stack_object != Some(stack_object) {
            return Err(invalid);
        }
        let request = cursor
            .evaluation
            .as_ref()
            .and_then(object_coins::pending)
            .ok_or(invalid)?;
        if request.next != count || !request.complete() {
            return Err(invalid);
        }
        let events = object_coins::committed_events(self, cursor, request).map_err(|_| invalid)?;
        let flips = events
            .iter()
            .filter_map(|event| match &event.kind {
                MagicEventKind::ObjectCoinFlip(flip) => {
                    Some(bind(flip.object).map(|object| ObjectCoinReceiptRow {
                        object,
                        heads: flip.heads(),
                    }))
                }
                _ => None,
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(ObjectCoinReceipt {
            stack_object,
            player: request.player,
            flips,
        }))
    }
}
