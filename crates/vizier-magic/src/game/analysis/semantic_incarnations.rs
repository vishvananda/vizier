//! Exact public incarnation identity, distinct from selected information snapshots
//! and from physical-card lineage across zone changes or concealment.
use super::SimulationError;
use super::simulation_actions::Context;
use crate::state::{LastKnownId, ObjectLocation};
use crate::{AnalysisHandle, MagicEngine};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticPastIncarnationHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticIncarnation {
    /// An explicit alias to the currently projected exact incarnation.
    Present(AnalysisHandle),
    /// A retained occurrence with no physical successor assertion. Private
    /// announced-source captures remain isolated from every other capture.
    Departed(SemanticPastIncarnationHandle),
}

#[derive(Default)]
pub(super) struct Incarnations {
    departed: BTreeMap<ObjectId, (ObjectLocation, SemanticPastIncarnationHandle)>,
    isolated: BTreeMap<LastKnownId, SemanticPastIncarnationHandle>,
}

impl Incarnations {
    pub(super) fn bind(
        &mut self,
        engine: &MagicEngine,
        context: &Context,
        id: LastKnownId,
    ) -> Result<SemanticIncarnation, SimulationError> {
        let query = engine.rules_query();
        let snapshot = query
            .last_known(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        // Reuse the disclosure owner even for direct component calls. A public
        // location does not override a private/recipient-scoped snapshot grant.
        super::semantic_references::recipient_retained_visible(engine, context.view.viewer, id)?;
        if snapshot.object.game != snapshot.game {
            return Err(SimulationError::InvalidObservation);
        }
        let region = query
            .active_game()
            .regions
            .get(snapshot.object.location.region)
            .ok_or(SimulationError::InvalidObservation)?;
        let visibility = match snapshot.object.location.container {
            Some(container) => {
                region
                    .containers
                    .get(container)
                    .ok_or(SimulationError::InvalidObservation)?
                    .visibility
            }
            None => region.visibility,
        };
        if visibility.requires_identity_epoch() {
            // LastKnownState does not retain the recipient's observation epoch.
            // Grouping these captures by raw ObjectId could reveal a hidden
            // shuffle/reordering association, even between identical cards.
            if !engine.public_announced_discard_snapshot(id) {
                return Err(SimulationError::IncompleteKnowledge);
            }
            // Only this disclosed capture is identified. Never group private
            // captures by ObjectId or follow their current physical successor.
            if let Some(handle) = self.isolated.get(&id) {
                return Ok(SemanticIncarnation::Departed(*handle));
            }
            let handle = self.allocate()?;
            self.isolated.insert(id, handle);
            return Ok(SemanticIncarnation::Departed(handle));
        }
        let object = snapshot.object.id;
        if let Some(current) = query.object(object) {
            if current.location != snapshot.object.location {
                return Err(SimulationError::InvalidObservation);
            }
            return context
                .bound_object(object)
                .map(SemanticIncarnation::Present);
        }
        if let Some((location, handle)) = self.departed.get(&object) {
            if *location != snapshot.object.location {
                return Err(SimulationError::InvalidObservation);
            }
            return Ok(SemanticIncarnation::Departed(*handle));
        }
        let handle = self.allocate()?;
        self.departed
            .insert(object, (snapshot.object.location, handle));
        Ok(SemanticIncarnation::Departed(handle))
    }

    fn allocate(&self) -> Result<SemanticPastIncarnationHandle, SimulationError> {
        let count = self.departed.len() + self.isolated.len();
        if count >= super::MAX_SIMULATION_PAST_OBJECTS {
            return Err(SimulationError::WorkBudget);
        }
        Ok(SemanticPastIncarnationHandle(count as u64 + 1))
    }
}
