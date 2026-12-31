//! Match-level allocator metadata for game-owned payloads.

use vizier_core::{
    ArenaError, ArenaSlotRef, EntityId, GenerationalArena, GenerationalArenaSnapshot, Shared,
};

use super::GameInstanceId;

/// Payload location is derived layout metadata, never serialized or hashed.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameEntityLocation {
    pub game: GameInstanceId,
    pub position: usize,
}

#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct GameEntityDirectory<K> {
    arena: Shared<GenerationalArena<K, GameEntityLocation>>,
}

impl<K> PartialEq for GameEntityDirectory<K> {
    fn eq(&self, other: &Self) -> bool {
        if self.arena.ptr_eq(&other.arena) {
            return true;
        }
        self.arena.free_stack() == other.arena.free_stack()
            && self.arena.slots().len() == other.arena.slots().len()
            && self
                .arena
                .slots()
                .zip(other.arena.slots())
                .all(|(left, right)| match (left, right) {
                    (
                        ArenaSlotRef::Vacant { generation: left },
                        ArenaSlotRef::Vacant { generation: right },
                    ) => left == right,
                    (
                        ArenaSlotRef::Occupied {
                            generation: left_generation,
                            value: left,
                        },
                        ArenaSlotRef::Occupied {
                            generation: right_generation,
                            value: right,
                        },
                    ) => left_generation == right_generation && left.game == right.game,
                    _ => false,
                })
    }
}

impl<K> Eq for GameEntityDirectory<K> {}

impl<K> Default for GameEntityDirectory<K> {
    fn default() -> Self {
        Self {
            arena: Shared::new(GenerationalArena::new()),
        }
    }
}

impl<K> GameEntityDirectory<K> {
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    #[inline]
    pub fn get(&self, id: EntityId<K>) -> Option<&GameEntityLocation> {
        self.arena.get(id)
    }

    #[inline]
    pub fn get_mut(&mut self, id: EntityId<K>) -> Option<&mut GameEntityLocation> {
        self.arena.get_mut(id)
    }

    #[inline]
    pub fn insert(&mut self, location: GameEntityLocation) -> Result<EntityId<K>, ArenaError> {
        self.arena.insert(location)
    }

    /// # Errors
    /// Rejects stale, vacant or generation-exhausted identities.
    #[inline]
    pub fn remove(&mut self, id: EntityId<K>) -> Result<GameEntityLocation, ArenaError> {
        self.arena.remove(id)
    }

    #[inline]
    pub fn rollback_insert(&mut self, id: EntityId<K>) -> Result<GameEntityLocation, ArenaError> {
        self.arena.rollback_insert(id)
    }

    #[inline]
    pub fn rollback_remove(
        &mut self,
        id: EntityId<K>,
        value: GameEntityLocation,
    ) -> Result<(), ArenaError> {
        self.arena.rollback_remove(id, value)
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (EntityId<K>, &GameEntityLocation)> {
        let rows = self.arena.iter();
        #[cfg(feature = "scan-profiling")]
        let rows = crate::state::scan_profile::track(
            rows,
            std::any::type_name::<K>(),
            crate::state::scan_profile::Scope::Match,
            crate::state::scan_profile::Rows::Directory,
        );
        rows
    }

    #[must_use]
    #[inline]
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// # Errors
    /// Rejects allocation requests exceeding arena capacity.
    #[inline]
    pub fn next_ids(&self, count: usize) -> Result<Vec<EntityId<K>>, ArenaError> {
        self.arena.next_ids(count)
    }

    /// # Errors
    /// Rejects allocation requests exceeding capacity or the live-entry limit.
    #[inline]
    pub fn next_ids_with_limit(
        &self,
        count: usize,
        maximum_live: usize,
    ) -> Result<Vec<EntityId<K>>, ArenaError> {
        self.arena.next_ids_with_limit(count, maximum_live)
    }

    #[must_use]
    #[inline]
    pub fn slot_count(&self) -> usize {
        self.arena.slot_count()
    }

    #[must_use]
    #[inline]
    pub fn slot_at(&self, index: usize) -> Option<ArenaSlotRef<'_, GameEntityLocation>> {
        self.arena.slot_at(index)
    }

    #[must_use]
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn slots(&self) -> impl ExactSizeIterator<Item = ArenaSlotRef<'_, GameEntityLocation>> {
        let rows = self.arena.slots();
        #[cfg(feature = "scan-profiling")]
        let rows = crate::state::scan_profile::track(
            rows,
            std::any::type_name::<K>(),
            crate::state::scan_profile::Scope::Match,
            crate::state::scan_profile::Rows::Slot,
        );
        rows
    }

    #[must_use]
    #[inline]
    pub fn free_stack(&self) -> &[u32] {
        self.arena.free_stack()
    }

    /// # Errors
    /// Rejects malformed allocator metadata; the owner validates payload locations.
    pub fn from_snapshot(
        snapshot: GenerationalArenaSnapshot<GameEntityLocation>,
    ) -> Result<Self, ArenaError> {
        Ok(Self {
            arena: Shared::new(GenerationalArena::from_snapshot(snapshot)?),
        })
    }
}
