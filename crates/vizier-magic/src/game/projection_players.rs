//! Public player facts, including persistent speed and its turn trigger flag.
#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

impl MagicEngine {
    pub(in crate::game) fn project_players(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleMagicPlayer> {
        self.active_game()
            .player_ring
            .iter()
            .copied()
            .map(|player| self.project_player(viewer, player, projection))
            .collect()
    }

    fn project_player(
        &self,
        viewer: PlayerId,
        player: PlayerId,
        projection: &mut ViewerProjection,
    ) -> VisibleMagicPlayer {
        let state = self.player(player).expect("player ring invariant");
        let hand = self.objects_in(self.location(ZoneKind::Hand, Some(player)));
        let library = self.objects_in(self.location(ZoneKind::Library, Some(player)));
        let graveyard = self.objects_in(self.location(ZoneKind::Graveyard, Some(player)));
        VisibleMagicPlayer {
            id: player,
            dungeon: super::venture::progress(self, player, projection),
            life: state.life.get(),
            monarch: state.designations.iter().any(|record| {
                record.kind == crate::state::MONARCH_DESIGNATION
                    && record.value == crate::state::TypedValue::Bool(true)
            }),
            speed: state.speed.value,
            speed_increase_triggered: state.speed.triggered_turn
                == Some(self.active_flow().turn.turn),
            hand_size: checked_len(hand.len()),
            hand: if self.viewer_controls_player(viewer, player)
                || self.hand_revealed_to_all(Some(player))
            {
                self.project_cards(viewer, hand, projection)
            } else {
                Vec::new()
            },
            library_size: checked_len(library.len()),
            graveyard: graveyard
                .iter()
                .filter_map(|object| self.card_definition(*object))
                .collect(),
            mana: self
                .in_flight
                .as_ref()
                // Staged mana belongs only to the payer's private preview.
                .filter(|value| {
                    projection.purpose() != ProjectionPurpose::PlayerView
                        && value.meta.player == player
                        && self.viewer_controls_player(viewer, value.decision_player)
                })
                .and_then(|_| self.in_flight_mana())
                .as_deref()
                .map_or_else(
                    || project_mana(&state.mana, state.unlimited_mana),
                    |mana| project_mana(mana, state.unlimited_mana),
                ),
        }
    }
}
