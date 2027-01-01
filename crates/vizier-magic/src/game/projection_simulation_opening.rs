#![forbid(clippy::wildcard_enum_match_arm)]
//! Public opening-round declarations plus the recipient's visible bottom choice.
use crate::{
    AnalysisHandle, MagicEngine, MagicView, ObjectGroupChoiceKind, SimulationError,
    SimulationOpeningBottom, ViewerProjection,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

impl MagicEngine {
    /// Opening round counters/statuses are public player facts. Both semantic
    /// observation and value evaluation use this projection owner.
    pub(in crate::game) fn project_opening_hand_state(
        &self,
        player: vizier_core::PlayerId,
    ) -> Option<crate::state::OpeningHandState> {
        self.player(player).map(|state| state.opening_hand)
    }

    pub(super) fn simulation_opening(
        &self,
        view: &MagicView,
        projection: &ViewerProjection,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<SimulationOpeningBottom>, SimulationError> {
        if !crate::game::turn::opening_hands_pending(&self.state) {
            return Ok(None);
        }
        let bottom = view
            .object_group
            .as_ref()
            .map(|choice| {
                let begins_on_battlefield = match choice.kind {
                    ObjectGroupChoiceKind::OpeningHandBottom
                        if choice.minimum == choice.maximum =>
                    {
                        false
                    }
                    ObjectGroupChoiceKind::PutPermanentFromHand if choice.minimum == 0 => true,
                    ObjectGroupChoiceKind::OpeningHandBottom
                    | ObjectGroupChoiceKind::PutPermanentFromHand
                    | ObjectGroupChoiceKind::CleanupDiscard
                    | ObjectGroupChoiceKind::SacrificePermanents
                    | ObjectGroupChoiceKind::LibrarySelection
                    | ObjectGroupChoiceKind::CostPayment
                    | ObjectGroupChoiceKind::CoordinatedLandSelection
                    | ObjectGroupChoiceKind::MiracleReveal
                    | ObjectGroupChoiceKind::RevealHandCards
                    | ObjectGroupChoiceKind::CommanderReturn
                    | ObjectGroupChoiceKind::FaceUpHost
                    | ObjectGroupChoiceKind::PlayerOrPlaneswalker
                    | ObjectGroupChoiceKind::PhaseOutSubset => {
                        return Err(SimulationError::UnsupportedTiming);
                    }
                };
                if !choice.ordered
                    || choice.cancelable
                    || choice.subject != view.viewer
                    || choice.authority != view.viewer
                    || !choice.prior_selections.is_empty()
                {
                    return Err(SimulationError::UnsupportedTiming);
                }
                let mut candidates = choice
                    .candidates
                    .iter()
                    .map(|handle| {
                        projection
                            .resolve(*handle)
                            .and_then(|object| {
                                bindings.iter().find_map(|(handle, bound)| {
                                    (*bound == object).then_some(*handle)
                                })
                            })
                            .ok_or(SimulationError::IncompleteKnowledge)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                candidates.sort();
                Ok(SimulationOpeningBottom {
                    player: choice.subject,
                    count: choice.maximum,
                    begins_on_battlefield,
                    candidates,
                })
            })
            .transpose()?;
        Ok(bottom)
    }
}
