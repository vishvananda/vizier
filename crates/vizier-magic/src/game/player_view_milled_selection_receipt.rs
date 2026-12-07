//! Authenticated public arrivals of the simultaneous mill that opened a choice.

use vizier_core::PlayerId;

use crate::{
    AnalysisHandle, MagicEngine, ObjectGroupChoiceKind, PlayerView, PlayerViewHistoryError,
    SemanticObjectReference, SemanticPendingSubject, SemanticResolvingReference, ViewerProjection,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilledSelectionReceipt {
    pub stack_object: AnalysisHandle,
    pub player: PlayerId,
    /// Face-up public arrivals only, including ineligible cards. A receiver
    /// evaluates eligibility from the pinned pack, not from the supplied choice.
    pub arrivals: Vec<AnalysisHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedMilledSelectionReceipt(MilledSelectionReceipt);

impl AdmittedMilledSelectionReceipt {
    pub(in crate::game) const fn receipt(&self) -> &MilledSelectionReceipt {
        &self.0
    }
}

pub(super) fn admit(
    view: &PlayerView,
    receipt: Option<&MilledSelectionReceipt>,
) -> Result<Option<AdmittedMilledSelectionReceipt>, PlayerViewHistoryError> {
    let Some(receipt) = receipt else {
        return Ok(None);
    };
    let graph = view.recipient().graph();
    let invalid = PlayerViewHistoryError::Pending;
    let choice = graph.pending_object_group.as_ref().ok_or(invalid)?;
    if !graph.pending
        || graph.resolving
            != Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(receipt.stack_object),
            ))
        || choice.subject != SemanticPendingSubject::ResolutionAbility(receipt.stack_object)
        || choice.decision_player != receipt.player
        || choice.source != Some(receipt.stack_object)
        || choice.kind != ObjectGroupChoiceKind::LibrarySelection
        || choice.minimum != 1
        || choice.maximum != 1
        || choice.ordered
        || !choice.inspected.is_empty()
        || receipt.arrivals.is_empty()
        || receipt.arrivals.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || receipt.arrivals.windows(2).any(|pair| pair[0] >= pair[1])
        || receipt.arrivals.iter().any(|arrival| {
            !graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .any(|row| row.handle == *arrival)
        })
        || choice.candidates.is_empty()
        || choice
            .candidates
            .iter()
            .any(|candidate| receipt.arrivals.binary_search(candidate).is_err())
    {
        return Err(invalid);
    }
    Ok(Some(AdmittedMilledSelectionReceipt(receipt.clone())))
}

impl MagicEngine {
    pub(in crate::game) fn milled_selection_receipt(
        &self,
        view: &PlayerView,
        projection: &ViewerProjection,
    ) -> Result<Option<MilledSelectionReceipt>, PlayerViewHistoryError> {
        // An observer who cannot answer this choice gets public card rows
        // from the committed mill, but no private decision metadata.
        if view.recipient().graph().pending_object_group.is_none() {
            return Ok(None);
        }
        let invalid = PlayerViewHistoryError::Pending;
        let Some(mill) = super::milled_card_selection::committed(self).map_err(|_| invalid)? else {
            return Ok(None);
        };
        if view.view().revision != self.state.revision
            || view.view().viewer != projection.viewer()
            || view.projection_epoch() != projection.epoch()
        {
            return Err(invalid);
        }
        let bind = |id| {
            projection
                .issued_handle(id)
                .map(AnalysisHandle)
                .ok_or(invalid)
        };
        let mut arrivals = mill
            .public_arrivals
            .into_iter()
            .map(bind)
            .collect::<Result<Vec<_>, _>>()?;
        arrivals.sort_unstable();
        Ok(Some(MilledSelectionReceipt {
            stack_object: bind(mill.stack)?,
            player: mill.player,
            arrivals,
        }))
    }

    /// Bind this authenticated native batch to the exact containing recipient view.
    ///
    /// # Errors
    /// The view and projection must match the live transaction and public choice.
    pub fn recipient_audit_milled_selection(
        &self,
        projection: &ViewerProjection,
        view: &PlayerView,
    ) -> Result<Option<AdmittedMilledSelectionReceipt>, PlayerViewHistoryError> {
        admit(
            view,
            self.milled_selection_receipt(view, projection)?.as_ref(),
        )
    }
}
