//! Derived caches share the owning runtime's lifetime, outside committed state.

use std::cell::Cell;

use super::RegionId;

/// Cached shared region IDs (`Battlefield`, `Exile`, `Command`, `Ante`)
/// verified against `GameInstanceState::regions` on every read.
#[derive(Debug, Default)]
pub(super) struct SharedRegionCache(Cell<[Option<RegionId>; 4]>);

impl SharedRegionCache {
    pub(super) fn get(&self) -> [Option<RegionId>; 4] {
        self.0.get()
    }

    pub(super) fn set(&self, ids: [Option<RegionId>; 4]) {
        self.0.set(ids);
    }
}

impl Clone for SharedRegionCache {
    fn clone(&self) -> Self {
        Self(Cell::new(self.0.get()))
    }
}

impl PartialEq for SharedRegionCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SharedRegionCache {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct GameIndexes {
    pub(super) shared_regions: SharedRegionCache,
    pub(super) object_markers: super::object_marker_index::ObjectMarkerIndexCache,
    pub(super) characteristics: super::CharacteristicEffectIndexCache,
    pub(super) conditional_durations: super::ConditionalDurationEffectIndexCache,
    pub(super) created_watchers: super::CreatedWatcherIndexCache,
    pub(super) proposals: super::ProposalEffectIndexCache,
    pub(super) static_sources: super::StaticContributionSourceIndexCache,
}

#[cfg(test)]
impl GameIndexes {
    pub(super) fn populated(&self) -> [bool; 4] {
        [
            self.characteristics.is_populated(),
            self.conditional_durations.is_populated(),
            self.proposals.is_populated(),
            self.static_sources.is_populated(),
        ]
    }
}
