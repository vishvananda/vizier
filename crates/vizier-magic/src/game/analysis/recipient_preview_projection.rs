//! Recipient presentation for UI quotes, never for bot rollout nodes.
use super::{PaymentPosition, SimulationError};
use crate::{AnalysisHandle, MagicView, ViewerProjection};

pub(super) struct PreviewProjection<'a> {
    root: &'a MagicView,
    projection: Option<ViewerProjection>,
}

impl<'a> PreviewProjection<'a> {
    pub(super) fn new(root: &'a MagicView) -> Self {
        Self {
            root,
            projection: None,
        }
    }

    /// Observe each committed hypothetical prefix boundary so a concealed and
    /// later revealed card cannot regain a revoked face/printing correlation.
    pub(super) fn observe(&mut self, position: &PaymentPosition) -> Result<(), SimulationError> {
        if self.projection.is_none() {
            let mut projection = ViewerProjection::for_player_view(self.root.viewer, 1);
            let rows = self
                .root
                .zones
                .iter()
                .flat_map(|zone| zone.cards.iter())
                .chain(
                    self.root
                        .players
                        .iter()
                        .flat_map(|player| player.hand.iter()),
                )
                .map(|card| (card.handle, card.lineage))
                .chain(
                    self.root
                        .battlefield
                        .iter()
                        .map(|row| (row.handle, row.lineage)),
                )
                .chain(self.root.stack.iter().map(|row| (row.handle, row.lineage)));
            let entries = rows
                .map(|(handle, lineage)| {
                    position
                        .root_bindings()
                        .get(&AnalysisHandle(handle))
                        .copied()
                        .map(|object| (object, lineage))
                        .ok_or(SimulationError::IncompleteKnowledge)
                })
                .collect::<Result<Vec<_>, _>>()?;
            projection
                .seed_lineages(entries)
                .ok_or(SimulationError::InvalidObservation)?;
            self.projection = Some(projection);
        }
        let _ = position.engine().project_with(
            self.projection
                .as_mut()
                .ok_or(SimulationError::InvalidObservation)?,
        );
        Ok(())
    }

    pub(super) fn fork(&self) -> Result<ViewerProjection, SimulationError> {
        self.projection
            .clone()
            .ok_or(SimulationError::InvalidObservation)
    }
}
