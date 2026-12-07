//! Public evidence for a committed library walk followed by an entry decision.

use vizier_core::PlayerId;

use crate::game::resolution_evaluation::library_mill;
use crate::state::{RegionScope, ZoneKind};
use crate::{
    AnalysisHandle, MagicEngine, PlayerView, PlayerViewHistoryError, SemanticObjectReference,
    SemanticReferenceTarget, SemanticResolvingReference, ViewerProjection,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryMillReceipt {
    pub stack_object: AnalysisHandle,
    pub player: PlayerId,
    pub creature: AnalysisHandle,
    pub visits: u64,
    pub arrivals: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdmittedLibraryMillReceipt(LibraryMillReceipt);

impl AdmittedLibraryMillReceipt {
    pub(crate) const fn receipt(self) -> LibraryMillReceipt {
        self.0
    }
}

pub(super) fn admit(
    view: &PlayerView,
    receipt: Option<LibraryMillReceipt>,
) -> Result<Option<AdmittedLibraryMillReceipt>, PlayerViewHistoryError> {
    let Some(receipt) = receipt else {
        return Ok(None);
    };
    let graph = view.recipient().graph();
    let invalid = PlayerViewHistoryError::Pending;
    if !graph.pending
        || graph.resolving
            != Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(receipt.stack_object),
            ))
        || receipt.arrivals <= 0
        || !u64::try_from(receipt.arrivals).is_ok_and(|arrivals| arrivals <= receipt.visits)
        || !graph
            .players
            .iter()
            .any(|player| player.id == receipt.player)
    {
        return Err(invalid);
    }
    let stack = graph
        .stack
        .iter()
        .find(|row| row.object == receipt.stack_object)
        .ok_or(invalid)?;
    if stack.references.activated.is_none()
        || !matches!(stack.references.target_groups.as_slice(), [targets]
            if targets.as_slice() == [SemanticReferenceTarget::Player(receipt.player)])
        || !stack.references.choices.as_ref().is_some_and(|choices| {
            matches!(choices.variables.as_slice(), [(crate::state::VariableId(0), x)] if x.get() >= receipt.arrivals)
        })
        || graph.pending_object_group.as_ref().is_some_and(|choice| choice.source != Some(receipt.creature))
    {
        return Err(invalid);
    }
    let region = graph
        .locations
        .regions
        .iter()
        .find(|region| {
            region.configuration.kind == ZoneKind::Graveyard
                && region.configuration.scope == RegionScope::Player(receipt.player)
        })
        .ok_or(invalid)?;
    if !graph.zones.iter().any(|zone| {
        zone.location.region == region.handle
            && zone
                .cards
                .iter()
                .any(|row| row.handle == receipt.creature && row.owner == receipt.player)
    }) {
        return Err(invalid);
    }
    Ok(Some(AdmittedLibraryMillReceipt(receipt)))
}

impl MagicEngine {
    pub(in crate::game) fn library_mill_receipt(
        &self,
        view: &PlayerView,
        projection: &ViewerProjection,
    ) -> Result<Option<LibraryMillReceipt>, PlayerViewHistoryError> {
        let Some(cursor) = &self.in_flight else {
            return Ok(None);
        };
        let Some(walk) = cursor
            .evaluation
            .as_ref()
            .and_then(library_mill::entry_receipt)
        else {
            return Ok(None);
        };
        let invalid = PlayerViewHistoryError::Pending;
        if view.view().revision != self.state.revision
            || view.view().viewer != projection.viewer()
            || view.projection_epoch() != projection.epoch()
        {
            return Err(invalid);
        }
        // The live cursor records each committed arrival. Native restoration
        // checks that cursor against its journal before it can export again.
        let stack = cursor.subject.object_opt().ok_or(invalid)?;
        if !walk.valid_progress() || !self.rules_query().is_resolving_object(stack) {
            return Err(invalid);
        }
        let bind = |id| {
            projection
                .issued_handle(id)
                .map(AnalysisHandle)
                .ok_or(invalid)
        };
        Ok(Some(LibraryMillReceipt {
            stack_object: bind(stack)?,
            player: walk.player,
            creature: bind(walk.creature.ok_or(invalid)?)?,
            visits: walk.visits,
            arrivals: walk.arrivals,
        }))
    }

    /// Reconstruct audit evidence from the committed production journal.
    ///
    /// # Errors
    /// Rejects a stale projection or a mismatched public arrival.
    pub fn recipient_audit_library_mill(
        &self,
        projection: &ViewerProjection,
        view: &PlayerView,
    ) -> Result<Option<AdmittedLibraryMillReceipt>, PlayerViewHistoryError> {
        admit(view, self.library_mill_receipt(view, projection)?)
    }
}
