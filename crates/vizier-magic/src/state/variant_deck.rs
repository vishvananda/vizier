//! Rules 314.2 and 904.4: a scheme deck stays in the command zone. It is a
//! hidden, ordered region of that zone which one player owns. A game without
//! such a deck has no such region.

use super::{GameInstanceState, RegionId, RegionOrder, RegionScope, VisibilityPolicy, ZoneKind};
use vizier_core::{ArenaError, PlayerId};

/// Whether the region is a deck of the command zone. Its cards are face down,
/// so none of their abilities function and no effect describes them.
pub(crate) fn is_variant_deck(region: &super::RegionState) -> bool {
    region.kind == ZoneKind::Command && matches!(region.scope, RegionScope::Player(_))
}

impl GameInstanceState {
    /// The deck of `player` in the command zone, if the player has one.
    #[must_use]
    pub fn variant_deck(&self, player: PlayerId) -> Option<RegionId> {
        self.regions.iter().find_map(|(id, region)| {
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Player(player))
                .then_some(id)
        })
    }

    /// Gives `player` an empty deck in the command zone, top at the end. A
    /// second call returns the same deck.
    ///
    /// # Errors
    ///
    /// Returns an arena error when the region cannot be allocated.
    pub fn add_variant_deck(&mut self, player: PlayerId) -> Result<RegionId, ArenaError> {
        if let Some(deck) = self.variant_deck(player) {
            return Ok(deck);
        }
        let configuration = super::RegionConfiguration {
            kind: ZoneKind::Command,
            scope: RegionScope::Player(player),
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Hidden,
        };
        self.regions
            .insert_with(|id| configuration.empty_region(id))
    }
}
