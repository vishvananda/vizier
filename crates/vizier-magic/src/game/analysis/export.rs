use crate::game::{InvalidAnalysisViewer, MagicEngine};

use super::{CombatAnalysisObservation, CombatAnalysisProfileId};

impl MagicEngine {
    /// Exports pairwise-combat facts without inspecting hidden effects or decks
    /// for admission. A public whole-pack mechanics gate runs in the importer.
    ///
    /// # Errors
    /// Rejects viewers outside the current public player topology.
    pub fn observe_combat_for_analysis(
        &self,
        viewer: vizier_core::PlayerId,
    ) -> Result<CombatAnalysisObservation, InvalidAnalysisViewer> {
        let observation = self.observe_for_analysis(viewer)?;
        let profile = if observation.players.len() == 2
            && self
                .rules_query()
                .players_are_opponents(observation.players[0].id, observation.players[1].id)
            && self.state.header.extension_hashes.is_empty()
            && self.state.header.has_builtin_format()
            && self.state.header.ruleset_hash == self.pack.ruleset().hash()
            && self.active_game().teams.is_empty()
        {
            CombatAnalysisProfileId::PrintedCombatV1
        } else {
            CombatAnalysisProfileId::Unsupported
        };
        Ok(CombatAnalysisObservation {
            profile,
            cardpack_hash: observation.cardpack_hash,
            viewer: observation.viewer,
            players: observation.players,
            battlefield: observation.battlefield,
            zones: observation.zones,
        })
    }
}
