//! Derived caches share the owning runtime's lifetime, outside committed state.

use std::cell::Cell;

use vizier_core::PlayerId;

use super::{PlayerRegions, RegionId};

/// Cached shared region IDs (`Battlefield`, `Exile`, `Command`, `Ante`)
/// verified against `GameInstanceState::regions` on every read.
#[derive(Debug, Default)]
pub(super) struct SharedRegionCache([Cell<Option<RegionId>>; 4]);

impl SharedRegionCache {
    #[inline]
    pub(super) fn get(&self, slot: usize) -> Option<RegionId> {
        self.0[slot].get()
    }

    #[inline]
    pub(super) fn set(&self, slot: usize, id: RegionId) {
        self.0[slot].set(Some(id));
    }
}

impl Clone for SharedRegionCache {
    fn clone(&self) -> Self {
        Self(std::array::from_fn(|index| Cell::new(self.0[index].get())))
    }
}

impl PartialEq for SharedRegionCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SharedRegionCache {}

/// Direct-mapped 4-seat cache of player region IDs (`Library`, `Hand`,
/// `Graveyard`), verified against `GameInstanceState::regions` on every read
/// so player-zone lookups avoid `BTreeMap` lookups on `GameInstanceState::players`.
#[derive(Debug, Default)]
pub(super) struct PlayerRegionCache([Cell<Option<(PlayerId, PlayerRegions)>>; 4]);

impl PlayerRegionCache {
    #[inline]
    pub(super) fn get(&self, player: PlayerId) -> Option<PlayerRegions> {
        let slot = (player.0 as usize) & 3;
        let (cached, regions) = self.0[slot].get()?;
        (cached == player).then_some(regions)
    }

    #[inline]
    pub(super) fn set(&self, player: PlayerId, regions: PlayerRegions) {
        let slot = (player.0 as usize) & 3;
        self.0[slot].set(Some((player, regions)));
    }
}

impl Clone for PlayerRegionCache {
    fn clone(&self) -> Self {
        Self(std::array::from_fn(|index| Cell::new(self.0[index].get())))
    }
}

impl PartialEq for PlayerRegionCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for PlayerRegionCache {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameIndexes {
    pub(super) shared_regions: SharedRegionCache,
    pub(super) player_regions: PlayerRegionCache,
    pub(super) object_markers: super::object_marker_index::ObjectMarkerIndexCache,
    pub(super) characteristics: super::CharacteristicEffectIndexCache,
    pub(super) conditional_durations: super::ConditionalDurationEffectIndexCache,
    pub(super) created_watchers: super::CreatedWatcherIndexCache,
    pub(super) proposals: super::ProposalEffectIndexCache,
    pub(super) static_sources: super::StaticContributionSourceIndexCache,
}

#[cfg(feature = "test-support")]
impl GameIndexes {
    #[must_use]
    pub fn populated(&self) -> [bool; 4] {
        [
            self.characteristics.is_populated(),
            self.conditional_durations.is_populated(),
            self.proposals.is_populated(),
            self.static_sources.is_populated(),
        ]
    }
}
