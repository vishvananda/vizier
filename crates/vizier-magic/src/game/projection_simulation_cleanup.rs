//! Cleanup is an explicit recipient-owned choice, never inferred from a large
//! hand or an opponent's private continuation.

use std::collections::BTreeMap;

use vizier_core::ObjectId;

use crate::{
    AnalysisHandle, MagicEngine, MagicView, ObjectGroupChoiceKind, SimulationCleanupDiscard,
    SimulationError, ViewerProjection,
};

impl MagicEngine {
    pub(super) fn simulation_cleanup(
        view: &MagicView,
        projection: &ViewerProjection,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<SimulationCleanupDiscard>, SimulationError> {
        let Some(choice) = &view.object_group else {
            return Ok(None);
        };
        if choice.kind == ObjectGroupChoiceKind::OpeningHandBottom
            || (choice.kind == ObjectGroupChoiceKind::PutPermanentFromHand && choice.ordered)
        {
            return Ok(None);
        }
        if choice.kind != ObjectGroupChoiceKind::CleanupDiscard
            || choice.subject != view.viewer
            || choice.authority != view.viewer
            || choice.ordered
            || choice.cancelable
            || !choice.prior_selections.is_empty()
        {
            return Err(SimulationError::UnsupportedTiming);
        }
        let mut candidates = choice
            .candidates
            .iter()
            .map(|candidate| {
                projection
                    .resolve(*candidate)
                    .and_then(|object| {
                        bindings
                            .iter()
                            .find_map(|(handle, bound)| (*bound == object).then_some(*handle))
                    })
                    .ok_or(SimulationError::IncompleteKnowledge)
            })
            .collect::<Result<Vec<_>, _>>()?;
        candidates.sort();
        Ok(Some(SimulationCleanupDiscard {
            player: choice.subject,
            minimum: choice.minimum,
            maximum: choice.maximum,
            candidates,
        }))
    }
}
