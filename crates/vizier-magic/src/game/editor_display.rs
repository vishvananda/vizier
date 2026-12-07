//! Private authoring display. Never a recipient/bot projection or command source.
use super::super::{MagicEngine, MagicView, ViewerProjection};
use crate::state::ZoneKind;

impl MagicEngine {
    /// Reuses normal public presentation while showing each player's own hand
    /// to the local author. Library identities remain in the separate editor
    /// projection; this display retains the ordinary physical library backs.
    ///
    /// This must only be exposed through the private local-authoring boundary.
    /// The caller must discard all action/decision authority before publishing it.
    ///
    /// # Panics
    /// Panics if the projection's viewer is not a player in this match.
    #[must_use]
    pub fn project_for_editor(&self, projection: &mut ViewerProjection) -> MagicView {
        let mut view = self.project_with(projection);
        for player in &mut view.players {
            let hand = self.objects_in(self.location(ZoneKind::Hand, Some(player.id)));
            player.hand = self.project_cards(player.id, hand, projection);
            if let Some(zone) = view
                .zones
                .iter_mut()
                .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(player.id))
            {
                zone.cards.clone_from(&player.hand);
            }
        }
        view.actions.clear();
        view
    }
}
