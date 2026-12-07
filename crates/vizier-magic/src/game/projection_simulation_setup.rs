//! Public immutable starting resources of the active game. No private setup
//! checkpoint, allocator identity, deck order or original RNG crosses this seam.
use crate::state::GameInt;
use crate::{MagicEngine, SimulationError};
use vizier_core::PlayerId;

impl MagicEngine {
    /// Observe original starting life separately from current life totals.
    /// These facts belong to the active game and must accompany the same root.
    ///
    /// # Errors
    /// Rejects a recipient outside the active game.
    pub fn simulation_starting_life(
        &self,
        viewer: PlayerId,
    ) -> Result<Vec<(PlayerId, GameInt)>, SimulationError> {
        let query = self.rules_query();
        if query.player(viewer).is_none() {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(query
            .active_game()
            .players
            .values()
            .map(|player| (player.id, player.starting_life))
            .collect())
    }
}
