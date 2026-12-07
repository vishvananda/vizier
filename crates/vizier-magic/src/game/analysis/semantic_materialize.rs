//! Native setup resources supplement the still-restricted admitted observation.
//! They are required facts, not assumptions inferred from current life totals.
use super::{ObservedSimulationPosition, SemanticPosition, SimulationError, SimulationHypothesis};
use crate::state::GameInt;
use std::collections::BTreeMap;
use vizier_core::PlayerId;

impl ObservedSimulationPosition {
    /// Construct using explicitly observed starting life, then install current
    /// life through the shared staged reducer before ordinary boundary processing.
    /// Every observed player must occur exactly once. Pairs are order-independent.
    /// The production topology constructor validates starting resource legality.
    ///
    /// This native extension preserves the existing profile admission limits.
    /// It is not a general topology/format importer or a portable V8 extension.
    /// The result deliberately exposes no V8 information key, which omits these
    /// extra public facts. Generic keys and coupled search remain separate work.
    ///
    /// # Errors
    /// Rejects missing/duplicate/foreign players, invalid starting resources,
    /// inconsistent hypotheses and unsupported observation capabilities.
    pub fn materialize_with_starting_life(
        &self,
        hypothesis: &SimulationHypothesis,
        starting_life: &[(PlayerId, GameInt)],
    ) -> Result<SemanticPosition, SimulationError> {
        if starting_life.len() != self.observation.players.len() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let mut resources = BTreeMap::new();
        for (player, life) in starting_life {
            if resources.insert(*player, *life).is_some() {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let mut topology = self.bootstrap_topology();
        for player in &mut topology.players {
            player.starting_life = resources
                .remove(&player.player)
                .ok_or(SimulationError::IncompleteKnowledge)?;
        }
        self.materialize_with_topology(hypothesis, &topology)?
            .into_semantic_position()
    }
}
