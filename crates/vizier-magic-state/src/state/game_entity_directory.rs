//! Match-level allocator metadata for game-owned payloads, stored in
//! chunked copy-on-write blocks so forked zone changes copy only the modified
//! 16-slot chunk rather than the entire directory.

use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::sync::Arc;

use smallvec::SmallVec;
use vizier_core::{
    ArenaError, ArenaSlotRef, ArenaSlotSnapshot, EntityId, GenerationalArenaSnapshot, Shared,
};

use super::GameInstanceId;

const DIR_CHUNK_SIZE: usize = 16;

/// Payload location is derived layout metadata, never serialized or hashed.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameEntityLocation {
    pub game: GameInstanceId,
    pub position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DirectorySlot {
    generation: u32,
    value: Option<GameEntityLocation>,
}

#[doc(hidden)]
#[derive(Debug)]
pub struct GameEntityDirectory<K> {
    chunks: Vec<Arc<SmallVec<[DirectorySlot; DIR_CHUNK_SIZE]>>>,
    slot_count: usize,
    live_count: usize,
    free: Shared<Vec<u32>>,
    marker: PhantomData<fn() -> K>,
}

impl<K> Clone for GameEntityDirectory<K> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            slot_count: self.slot_count,
            live_count: self.live_count,
            free: self.free.clone(),
            marker: PhantomData,
        }
    }
}

impl<K> PartialEq for GameEntityDirectory<K> {
    fn eq(&self, other: &Self) -> bool {
        if self.slot_count != other.slot_count
            || self.live_count != other.live_count
            || self.free != other.free
        {
            return false;
        }
        debug_assert_eq!(self.chunks.len(), other.chunks.len());
        self.chunks
            .iter()
            .zip(&other.chunks)
            .all(|(left_chunk, right_chunk)| {
                Arc::ptr_eq(left_chunk, right_chunk)
                    || (left_chunk.len() == right_chunk.len()
                        && left_chunk
                            .iter()
                            .zip(right_chunk.iter())
                            .all(|(left, right)| {
                                left.generation == right.generation
                                    && match (&left.value, &right.value) {
                                        (None, None) => true,
                                        (Some(l), Some(r)) => l.game == r.game,
                                        _ => false,
                                    }
                            }))
            })
    }
}

impl<K> Eq for GameEntityDirectory<K> {}

impl<K> Default for GameEntityDirectory<K> {
    #[inline]
    fn default() -> Self {
        Self {
            chunks: Vec::new(),
            slot_count: 0,
            live_count: 0,
            free: Shared::new(Vec::new()),
            marker: PhantomData,
        }
    }
}

pub struct DirectorySlots<'a> {
    chunks: &'a [Arc<SmallVec<[DirectorySlot; DIR_CHUNK_SIZE]>>],
    index: usize,
    end: usize,
}

impl<'a> Iterator for DirectorySlots<'a> {
    type Item = ArenaSlotRef<'a, GameEntityLocation>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.end {
            return None;
        }
        let idx = self.index;
        self.index += 1;
        let slot = &self.chunks[idx / DIR_CHUNK_SIZE][idx % DIR_CHUNK_SIZE];
        Some(match &slot.value {
            Some(value) => ArenaSlotRef::Occupied {
                generation: slot.generation,
                value,
            },
            None => ArenaSlotRef::Vacant {
                generation: slot.generation,
            },
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.end - self.index;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for DirectorySlots<'_> {}

impl<K> GameEntityDirectory<K> {
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn slot_ref(&self, index: usize) -> Option<&DirectorySlot> {
        self.chunks
            .get(index / DIR_CHUNK_SIZE)?
            .get(index % DIR_CHUNK_SIZE)
    }

    #[must_use]
    #[inline]
    pub fn get(&self, id: EntityId<K>) -> Option<&GameEntityLocation> {
        let index = usize::try_from(id.slot).ok()?;
        let slot = self.slot_ref(index)?;
        (slot.generation == id.generation)
            .then_some(slot.value.as_ref())
            .flatten()
    }

    #[inline]
    pub fn get_mut(&mut self, id: EntityId<K>) -> Option<&mut GameEntityLocation> {
        let index = usize::try_from(id.slot).ok()?;
        {
            let slot = self.slot_ref(index)?;
            if slot.generation != id.generation || slot.value.is_none() {
                return None;
            }
        }
        let chunk = Arc::make_mut(&mut self.chunks[index / DIR_CHUNK_SIZE]);
        chunk[index % DIR_CHUNK_SIZE].value.as_mut()
    }

    #[inline]
    pub fn insert(&mut self, location: GameEntityLocation) -> Result<EntityId<K>, ArenaError> {
        if let Some(&slot_index) = self.free.last() {
            let index = usize::try_from(slot_index)
                .map_err(|_| ArenaError::InvalidSnapshot("free slot is out of bounds"))?;
            let generation = {
                let slot = self
                    .slot_ref(index)
                    .ok_or(ArenaError::InvalidSnapshot("free slot is out of bounds"))?;
                if slot.value.is_some() {
                    return Err(ArenaError::InvalidSnapshot("free slot is occupied"));
                }
                slot.generation
            };
            self.free.pop();
            let chunk = Arc::make_mut(&mut self.chunks[index / DIR_CHUNK_SIZE]);
            chunk[index % DIR_CHUNK_SIZE].value = Some(location);
            self.live_count += 1;
            return Ok(EntityId::from_parts(slot_index, generation));
        }
        let maximum_slots = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        if self.slot_count >= maximum_slots {
            return Err(ArenaError::CapacityExceeded);
        }
        let slot = u32::try_from(self.slot_count).map_err(|_| ArenaError::CapacityExceeded)?;
        if self
            .chunks
            .last()
            .is_none_or(|chunk| chunk.len() == DIR_CHUNK_SIZE)
        {
            let mut chunk = SmallVec::new();
            chunk.push(DirectorySlot {
                generation: 1,
                value: Some(location),
            });
            self.chunks.push(Arc::new(chunk));
        } else {
            let last = self.chunks.last_mut().expect("non-empty chunks");
            Arc::make_mut(last).push(DirectorySlot {
                generation: 1,
                value: Some(location),
            });
        }
        self.slot_count += 1;
        self.live_count += 1;
        Ok(EntityId::from_parts(slot, 1))
    }

    /// # Errors
    /// Rejects stale, vacant or generation-exhausted identities.
    #[inline]
    pub fn remove(&mut self, id: EntityId<K>) -> Result<GameEntityLocation, ArenaError> {
        let index = usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?;
        let next_generation = {
            let slot = self.slot_ref(index).ok_or(ArenaError::StaleId)?;
            if slot.generation != id.generation {
                return Err(ArenaError::StaleId);
            }
            if slot.value.is_none() {
                return Err(ArenaError::Vacant);
            }
            slot.generation
                .checked_add(1)
                .ok_or(ArenaError::GenerationExhausted { slot: id.slot })?
        };
        let chunk = Arc::make_mut(&mut self.chunks[index / DIR_CHUNK_SIZE]);
        let slot = &mut chunk[index % DIR_CHUNK_SIZE];
        let value = slot.value.take().ok_or(ArenaError::Vacant)?;
        slot.generation = next_generation;
        self.free.push(id.slot);
        self.live_count -= 1;
        Ok(value)
    }

    #[inline]
    pub fn rollback_insert(&mut self, id: EntityId<K>) -> Result<GameEntityLocation, ArenaError> {
        let index = usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?;
        {
            let slot = self.slot_ref(index).ok_or(ArenaError::StaleId)?;
            if slot.generation != id.generation {
                return Err(ArenaError::StaleId);
            }
            if slot.value.is_none() {
                return Err(ArenaError::Vacant);
            }
        }
        let chunk = Arc::make_mut(&mut self.chunks[index / DIR_CHUNK_SIZE]);
        let value = chunk[index % DIR_CHUNK_SIZE]
            .value
            .take()
            .ok_or(ArenaError::Vacant)?;
        self.live_count -= 1;
        if id.generation == 1 && index + 1 == self.slot_count {
            chunk.pop();
            if chunk.is_empty() {
                self.chunks.pop();
            }
            self.slot_count -= 1;
        } else {
            self.free.push(id.slot);
        }
        Ok(value)
    }

    #[inline]
    pub fn rollback_remove(
        &mut self,
        id: EntityId<K>,
        value: GameEntityLocation,
    ) -> Result<(), ArenaError> {
        if self.free.last().copied() != Some(id.slot) {
            return Err(ArenaError::InvalidSnapshot(
                "removed slot is not the free-stack frontier",
            ));
        }
        let index = usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?;
        {
            let slot = self.slot_ref(index).ok_or(ArenaError::StaleId)?;
            if slot.value.is_some() || slot.generation != id.generation.saturating_add(1) {
                return Err(ArenaError::StaleId);
            }
        }
        self.free.pop();
        let chunk = Arc::make_mut(&mut self.chunks[index / DIR_CHUNK_SIZE]);
        let slot = &mut chunk[index % DIR_CHUNK_SIZE];
        slot.generation = id.generation;
        slot.value = Some(value);
        self.live_count += 1;
        Ok(())
    }

    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (EntityId<K>, &GameEntityLocation)> {
        let rows = self
            .chunks
            .iter()
            .enumerate()
            .flat_map(|(chunk_idx, chunk)| {
                let base = chunk_idx * DIR_CHUNK_SIZE;
                chunk.iter().enumerate().filter_map(move |(offset, entry)| {
                    let value = entry.value.as_ref()?;
                    let slot = u32::try_from(base + offset).ok()?;
                    Some((EntityId::from_parts(slot, entry.generation), value))
                })
            });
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
        self.live_count
    }

    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.live_count == 0
    }

    /// # Errors
    /// Rejects allocation requests exceeding arena capacity.
    #[inline]
    pub fn next_ids(&self, count: usize) -> Result<Vec<EntityId<K>>, ArenaError> {
        let maximum_live = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        self.next_ids_with_limit(count, maximum_live)
    }

    /// # Errors
    /// Rejects allocation requests exceeding capacity or the live-entry limit.
    #[inline]
    pub fn next_ids_with_limit(
        &self,
        count: usize,
        maximum_live: usize,
    ) -> Result<Vec<EntityId<K>>, ArenaError> {
        if count > maximum_live.saturating_sub(self.live_count) {
            return Err(ArenaError::CapacityExceeded);
        }
        let reused = self.free.len().min(count);
        let appended = count - reused;
        let maximum_slots = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        if appended > maximum_slots.saturating_sub(self.slot_count) {
            return Err(ArenaError::CapacityExceeded);
        }
        let mut result = Vec::new();
        result
            .try_reserve_exact(count)
            .map_err(|_| ArenaError::CapacityExceeded)?;
        for &slot in self.free.iter().rev().take(count) {
            let index = usize::try_from(slot).map_err(|_| ArenaError::StaleId)?;
            let entry = self.slot_ref(index).ok_or(ArenaError::StaleId)?;
            result.push(EntityId::from_parts(slot, entry.generation));
        }
        let start = u32::try_from(self.slot_count).map_err(|_| ArenaError::CapacityExceeded)?;
        for offset in 0..appended {
            let offset = u32::try_from(offset).map_err(|_| ArenaError::CapacityExceeded)?;
            let slot = start
                .checked_add(offset)
                .ok_or(ArenaError::CapacityExceeded)?;
            result.push(EntityId::from_parts(slot, 1));
        }
        Ok(result)
    }

    #[must_use]
    #[inline]
    pub fn slot_count(&self) -> usize {
        self.slot_count
    }

    #[must_use]
    #[inline]
    pub fn slot_at(&self, index: usize) -> Option<ArenaSlotRef<'_, GameEntityLocation>> {
        self.slot_ref(index).map(|slot| match &slot.value {
            Some(value) => ArenaSlotRef::Occupied {
                generation: slot.generation,
                value,
            },
            None => ArenaSlotRef::Vacant {
                generation: slot.generation,
            },
        })
    }

    #[must_use]
    #[cfg_attr(feature = "scan-profiling", track_caller)]
    #[inline]
    pub fn slots(&self) -> impl ExactSizeIterator<Item = ArenaSlotRef<'_, GameEntityLocation>> {
        let rows = DirectorySlots {
            chunks: &self.chunks,
            index: 0,
            end: self.slot_count,
        };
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
        &self.free
    }

    /// # Errors
    /// Rejects malformed allocator metadata; the owner validates payload locations.
    pub fn from_snapshot(
        snapshot: GenerationalArenaSnapshot<GameEntityLocation>,
    ) -> Result<Self, ArenaError> {
        u32::try_from(snapshot.slots.len()).map_err(|_| ArenaError::CapacityExceeded)?;
        if snapshot.slots.iter().any(|slot| match slot {
            ArenaSlotSnapshot::Vacant { generation }
            | ArenaSlotSnapshot::Occupied { generation, .. } => *generation == 0,
        }) {
            return Err(ArenaError::InvalidSnapshot("slot generation is zero"));
        }
        let mut free_set = BTreeSet::new();
        for &free in &snapshot.free {
            if !free_set.insert(free) {
                return Err(ArenaError::InvalidSnapshot("duplicate free slot"));
            }
            let index = usize::try_from(free)
                .map_err(|_| ArenaError::InvalidSnapshot("free slot is out of bounds"))?;
            let Some(slot) = snapshot.slots.get(index) else {
                return Err(ArenaError::InvalidSnapshot("free slot is out of bounds"));
            };
            if matches!(slot, ArenaSlotSnapshot::Occupied { .. }) {
                return Err(ArenaError::InvalidSnapshot("free slot is occupied"));
            }
        }
        for (index, slot) in (0_u32..).zip(snapshot.slots.iter()) {
            if matches!(slot, ArenaSlotSnapshot::Vacant { .. }) && !free_set.contains(&index) {
                return Err(ArenaError::InvalidSnapshot("vacant slot is not free"));
            }
        }
        let slot_count = snapshot.slots.len();
        let mut live_count = 0_usize;
        let mut chunks = Vec::with_capacity(slot_count.div_ceil(DIR_CHUNK_SIZE));
        let mut iter = snapshot.slots.into_iter();
        while iter.len() > 0 {
            let mut chunk = SmallVec::new();
            for slot in iter.by_ref().take(DIR_CHUNK_SIZE) {
                match slot {
                    ArenaSlotSnapshot::Vacant { generation } => {
                        chunk.push(DirectorySlot {
                            generation,
                            value: None,
                        });
                    }
                    ArenaSlotSnapshot::Occupied { generation, value } => {
                        live_count += 1;
                        chunk.push(DirectorySlot {
                            generation,
                            value: Some(value),
                        });
                    }
                }
            }
            chunks.push(Arc::new(chunk));
        }
        Ok(Self {
            chunks,
            slot_count,
            live_count,
            free: Shared::new(snapshot.free),
            marker: PhantomData,
        })
    }
}
