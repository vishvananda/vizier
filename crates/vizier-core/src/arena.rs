use std::collections::BTreeSet;
use std::fmt;
use std::marker::PhantomData;

use crate::{CanonicalEncode, CanonicalHasher};

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DenseId<K> {
    index: u32,
    marker: PhantomData<fn() -> K>,
}

impl<K> DenseId<K> {
    #[must_use]
    pub const fn from_index(index: u32) -> Self {
        Self {
            index,
            marker: PhantomData,
        }
    }

    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }
}

impl<K> CanonicalEncode for DenseId<K> {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.u32(self.index);
    }
}

impl<K> Clone for DenseId<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for DenseId<K> {}

impl<K> fmt::Debug for DenseId<K> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("DenseId").field(&self.index).finish()
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityId<K> {
    pub slot: u32,
    pub generation: u32,
    marker: PhantomData<fn() -> K>,
}

impl<K> EntityId<K> {
    /// Constructs an identity whose generation is known to be valid.
    ///
    /// # Panics
    ///
    /// Panics when `generation` is zero. Untrusted decoders must use
    /// [`Self::try_from_parts`].
    #[must_use]
    pub const fn from_parts(slot: u32, generation: u32) -> Self {
        assert!(generation != 0, "entity generation must be nonzero");
        Self {
            slot,
            generation,
            marker: PhantomData,
        }
    }

    /// Validates and constructs an identity from boundary values.
    ///
    /// # Errors
    ///
    /// Returns `InvalidSnapshot` when `generation` is zero.
    pub const fn try_from_parts(slot: u32, generation: u32) -> Result<Self, ArenaError> {
        if generation == 0 {
            Err(ArenaError::InvalidSnapshot("entity generation is zero"))
        } else {
            Ok(Self {
                slot,
                generation,
                marker: PhantomData,
            })
        }
    }
}

impl<K> CanonicalEncode for EntityId<K> {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.u32(self.slot);
        hasher.u32(self.generation);
    }
}

impl<K> Clone for EntityId<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for EntityId<K> {}

impl<K> fmt::Debug for EntityId<K> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EntityId")
            .field("slot", &self.slot)
            .field("generation", &self.generation)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArenaError {
    CapacityExceeded,
    GenerationExhausted { slot: u32 },
    InvalidSnapshot(&'static str),
    StaleId,
    Vacant,
}

impl fmt::Display for ArenaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapacityExceeded => formatter.write_str("arena capacity exceeds u32"),
            Self::GenerationExhausted { slot } => {
                write!(formatter, "arena generation exhausted for slot {slot}")
            }
            Self::InvalidSnapshot(reason) => write!(formatter, "invalid arena snapshot: {reason}"),
            Self::StaleId => formatter.write_str("arena ID has a stale generation"),
            Self::Vacant => formatter.write_str("arena ID refers to a vacant slot"),
        }
    }
}

impl std::error::Error for ArenaError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenseArena<K, T> {
    values: Vec<T>,
    marker: PhantomData<fn() -> K>,
}

impl<K, T> Default for DenseArena<K, T> {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            marker: PhantomData,
        }
    }
}

impl<K, T> DenseArena<K, T> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn from_values(values: Vec<T>) -> Option<Self> {
        u32::try_from(values.len()).ok().map(|_| Self {
            values,
            marker: PhantomData,
        })
    }

    /// Appends a value and returns its stable dense ID.
    ///
    /// # Errors
    ///
    /// Returns `CapacityExceeded` when another ID would exceed `u32`.
    pub fn insert(&mut self, value: T) -> Result<DenseId<K>, ArenaError> {
        self.insert_with(|_| value)
    }

    /// Appends a value constructed with its stable ID.
    ///
    /// # Errors
    ///
    /// Returns `CapacityExceeded` when another ID would exceed `u32`.
    pub fn insert_with(
        &mut self,
        make_value: impl FnOnce(DenseId<K>) -> T,
    ) -> Result<DenseId<K>, ArenaError> {
        let maximum_values = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        if self.values.len() >= maximum_values {
            return Err(ArenaError::CapacityExceeded);
        }
        let index = u32::try_from(self.values.len()).map_err(|_| ArenaError::CapacityExceeded)?;
        let id = DenseId::from_index(index);
        self.values.push(make_value(id));
        Ok(id)
    }

    #[must_use]
    pub fn get(&self, id: DenseId<K>) -> Option<&T> {
        self.values.get(usize::try_from(id.index).ok()?)
    }

    #[must_use]
    pub fn get_mut(&mut self, id: DenseId<K>) -> Option<&mut T> {
        self.values.get_mut(usize::try_from(id.index).ok()?)
    }

    /// Undoes an uncommitted append, without copying the preceding arena.
    /// The ID must name the last entry. Committed identities must not be
    /// removed through this operation or subsequently reused.
    pub fn rollback_insert(&mut self, id: DenseId<K>) -> Option<T> {
        (usize::try_from(id.index).ok()?.checked_add(1)? == self.values.len())
            .then(|| self.values.pop())
            .flatten()
    }

    pub fn iter(&self) -> impl Iterator<Item = (DenseId<K>, &T)> {
        (0_u32..)
            .zip(self.values.iter())
            .map(|(index, value)| (DenseId::from_index(index), value))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (DenseId<K>, &mut T)> {
        (0_u32..)
            .zip(self.values.iter_mut())
            .map(|(index, value)| (DenseId::from_index(index), value))
    }

    #[must_use]
    pub fn values(&self) -> &[T] {
        &self.values
    }

    /// Undoes the most recent append without changing any earlier identity.
    ///
    /// # Errors
    ///
    /// Returns `InvalidSnapshot` if `id` is not the final allocated identity.
    pub fn rollback_append(&mut self, id: DenseId<K>) -> Result<T, ArenaError> {
        if usize::try_from(id.index())
            .ok()
            .and_then(|index| index.checked_add(1))
            != Some(self.values.len())
        {
            return Err(ArenaError::InvalidSnapshot(
                "rollback is not the final dense identity",
            ));
        }
        self.values
            .pop()
            .ok_or(ArenaError::InvalidSnapshot("empty dense arena"))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaSlotRef<'a, T> {
    Vacant { generation: u32 },
    Occupied { generation: u32, value: &'a T },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArenaSlotSnapshot<T> {
    Vacant { generation: u32 },
    Occupied { generation: u32, value: T },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationalArenaSnapshot<T> {
    pub slots: Vec<ArenaSlotSnapshot<T>>,
    pub free: Vec<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GenerationalArena<K, T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    marker: PhantomData<fn() -> K>,
}

impl<K, T: Clone> Clone for GenerationalArena<K, T> {
    fn clone(&self) -> Self {
        Self {
            slots: self.slots.clone(),
            free: self.free.clone(),
            marker: PhantomData,
        }
    }
}

impl<K, T> Default for GenerationalArena<K, T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            marker: PhantomData,
        }
    }
}

impl<K, T> GenerationalArena<K, T> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a value in deterministic free-stack order.
    ///
    /// # Errors
    ///
    /// Returns `CapacityExceeded` when a new slot would exceed `u32`.
    pub fn insert(&mut self, value: T) -> Result<EntityId<K>, ArenaError> {
        self.insert_with(|_| value)
    }

    /// Inserts a value constructed with its deterministic generational ID.
    ///
    /// # Errors
    ///
    /// Returns an allocator error when a new slot exceeds `u32` or the free
    /// stack violates its validated invariants.
    pub fn insert_with(
        &mut self,
        make_value: impl FnOnce(EntityId<K>) -> T,
    ) -> Result<EntityId<K>, ArenaError> {
        if let Some(slot_index) = self.free.pop() {
            let Some(slot) = usize::try_from(slot_index)
                .ok()
                .and_then(|index| self.slots.get_mut(index))
            else {
                self.free.push(slot_index);
                return Err(ArenaError::InvalidSnapshot("free slot is out of bounds"));
            };
            if slot.value.is_some() {
                self.free.push(slot_index);
                return Err(ArenaError::InvalidSnapshot("free slot is occupied"));
            }
            let id = EntityId::from_parts(slot_index, slot.generation);
            slot.value = Some(make_value(id));
            return Ok(id);
        }
        let maximum_slots = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        if self.slots.len() >= maximum_slots {
            return Err(ArenaError::CapacityExceeded);
        }
        let slot = u32::try_from(self.slots.len()).map_err(|_| ArenaError::CapacityExceeded)?;
        let id = EntityId::from_parts(slot, 1);
        self.slots.push(Slot {
            generation: 1,
            value: Some(make_value(id)),
        });
        Ok(id)
    }

    #[must_use]
    pub fn get(&self, id: EntityId<K>) -> Option<&T> {
        let slot = self.slots.get(usize::try_from(id.slot).ok()?)?;
        (slot.generation == id.generation)
            .then_some(slot.value.as_ref())
            .flatten()
    }

    #[must_use]
    pub fn get_mut(&mut self, id: EntityId<K>) -> Option<&mut T> {
        let slot = self.slots.get_mut(usize::try_from(id.slot).ok()?)?;
        (slot.generation == id.generation)
            .then_some(slot.value.as_mut())
            .flatten()
    }

    /// Removes a live value and invalidates its generation.
    ///
    /// # Errors
    ///
    /// Returns a typed error for a stale, vacant, or exhausted slot. The arena
    /// remains unchanged on error.
    pub fn remove(&mut self, id: EntityId<K>) -> Result<T, ArenaError> {
        let slot = self
            .slots
            .get_mut(usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?)
            .ok_or(ArenaError::StaleId)?;
        if slot.generation != id.generation {
            return Err(ArenaError::StaleId);
        }
        if slot.value.is_none() {
            return Err(ArenaError::Vacant);
        }
        let generation = slot
            .generation
            .checked_add(1)
            .ok_or(ArenaError::GenerationExhausted { slot: id.slot })?;
        let value = slot.value.take().ok_or(ArenaError::Vacant)?;
        slot.generation = generation;
        self.free.push(id.slot);
        Ok(value)
    }

    /// Reverses the most recent insertion without advancing its generation.
    ///
    /// This is a transaction-journal primitive. Calls must follow strict LIFO
    /// order relative to insertions and removals on this arena.
    ///
    /// # Errors
    ///
    /// Returns a typed error if `id` is stale, vacant, or not the insertion at
    /// the allocator frontier.
    #[doc(hidden)]
    pub fn rollback_insert(&mut self, id: EntityId<K>) -> Result<T, ArenaError> {
        let index = usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?;
        let slot = self.slots.get_mut(index).ok_or(ArenaError::StaleId)?;
        if slot.generation != id.generation {
            return Err(ArenaError::StaleId);
        }
        let value = slot.value.take().ok_or(ArenaError::Vacant)?;
        if id.generation == 1 && index + 1 == self.slots.len() {
            self.slots.pop();
        } else {
            self.free.push(id.slot);
        }
        Ok(value)
    }

    /// Reverses the most recent removal without changing the removed ID.
    ///
    /// This is a transaction-journal primitive. Calls must follow strict LIFO
    /// order relative to insertions and removals on this arena.
    ///
    /// # Errors
    ///
    /// Returns a typed error if the removed slot is not the current free-stack
    /// frontier or its generation does not immediately follow `id`.
    #[doc(hidden)]
    pub fn rollback_remove(&mut self, id: EntityId<K>, value: T) -> Result<(), ArenaError> {
        if self.free.last().copied() != Some(id.slot) {
            return Err(ArenaError::InvalidSnapshot(
                "removed slot is not the free-stack frontier",
            ));
        }
        let slot = self
            .slots
            .get_mut(usize::try_from(id.slot).map_err(|_| ArenaError::StaleId)?)
            .ok_or(ArenaError::StaleId)?;
        if slot.value.is_some() || slot.generation != id.generation.saturating_add(1) {
            return Err(ArenaError::StaleId);
        }
        self.free.pop();
        slot.generation = id.generation;
        slot.value = Some(value);
        Ok(())
    }

    #[must_use]
    pub fn contains(&self, id: EntityId<K>) -> bool {
        self.get(id).is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = (EntityId<K>, &T)> {
        (0_u32..)
            .zip(self.slots.iter())
            .filter_map(|(slot, entry)| {
                let value = entry.value.as_ref()?;
                Some((EntityId::from_parts(slot, entry.generation), value))
            })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (EntityId<K>, &mut T)> {
        (0_u32..)
            .zip(self.slots.iter_mut())
            .filter_map(|(slot, entry)| {
                let value = entry.value.as_mut()?;
                Some((EntityId::from_parts(slot, entry.generation), value))
            })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.value.is_some())
            .count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Predicts the identities assigned by the next insertions without
    /// changing allocator state.
    ///
    /// # Errors
    ///
    /// Returns `CapacityExceeded` if appended slots would exceed `u32`.
    pub fn next_ids(&self, count: usize) -> Result<Vec<EntityId<K>>, ArenaError> {
        let maximum_live = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        self.next_ids_with_limit(count, maximum_live)
    }

    /// Predicts identities while enforcing a configured live-entry limit.
    ///
    /// # Errors
    ///
    /// Returns `CapacityExceeded` before allocation when `count` exceeds the
    /// configured live limit, the identity domain, or available memory.
    pub fn next_ids_with_limit(
        &self,
        count: usize,
        maximum_live: usize,
    ) -> Result<Vec<EntityId<K>>, ArenaError> {
        if count > maximum_live.saturating_sub(self.len()) {
            return Err(ArenaError::CapacityExceeded);
        }
        let reused = self.free.len().min(count);
        let appended = count - reused;
        let maximum_slots = usize::try_from(u32::MAX).unwrap_or(usize::MAX);
        if appended > maximum_slots.saturating_sub(self.slots.len()) {
            return Err(ArenaError::CapacityExceeded);
        }
        let mut result = Vec::new();
        result
            .try_reserve_exact(count)
            .map_err(|_| ArenaError::CapacityExceeded)?;
        for slot in self.free.iter().rev().take(count) {
            let entry = self
                .slots
                .get(usize::try_from(*slot).map_err(|_| ArenaError::StaleId)?)
                .ok_or(ArenaError::StaleId)?;
            result.push(EntityId::from_parts(*slot, entry.generation));
        }
        let start = u32::try_from(self.slots.len()).map_err(|_| ArenaError::CapacityExceeded)?;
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
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn slot_at(&self, index: usize) -> Option<ArenaSlotRef<'_, T>> {
        self.slots.get(index).map(|slot| match &slot.value {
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
    pub fn slots(&self) -> impl ExactSizeIterator<Item = ArenaSlotRef<'_, T>> {
        self.slots.iter().map(|slot| match &slot.value {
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
    pub fn free_stack(&self) -> &[u32] {
        &self.free
    }
}

impl<K, T: Clone> GenerationalArena<K, T> {
    #[must_use]
    pub fn snapshot(&self) -> GenerationalArenaSnapshot<T> {
        GenerationalArenaSnapshot {
            slots: self
                .slots
                .iter()
                .map(|slot| match &slot.value {
                    Some(value) => ArenaSlotSnapshot::Occupied {
                        generation: slot.generation,
                        value: value.clone(),
                    },
                    None => ArenaSlotSnapshot::Vacant {
                        generation: slot.generation,
                    },
                })
                .collect(),
            free: self.free.clone(),
        }
    }
}

impl<K, T> GenerationalArena<K, T> {
    /// Restores an arena after checking its allocator state.
    ///
    /// # Errors
    ///
    /// Returns `InvalidSnapshot` for an oversized arena, duplicate or invalid
    /// free slot, or a vacant slot absent from the free stack.
    pub fn from_snapshot(snapshot: GenerationalArenaSnapshot<T>) -> Result<Self, ArenaError> {
        u32::try_from(snapshot.slots.len()).map_err(|_| ArenaError::CapacityExceeded)?;
        if snapshot.slots.iter().any(|slot| match slot {
            ArenaSlotSnapshot::Vacant { generation }
            | ArenaSlotSnapshot::Occupied { generation, .. } => *generation == 0,
        }) {
            return Err(ArenaError::InvalidSnapshot("slot generation is zero"));
        }
        let mut free_set = BTreeSet::new();
        for free in &snapshot.free {
            if !free_set.insert(*free) {
                return Err(ArenaError::InvalidSnapshot("duplicate free slot"));
            }
            let index = usize::try_from(*free)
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
        Ok(Self {
            slots: snapshot
                .slots
                .into_iter()
                .map(|slot| match slot {
                    ArenaSlotSnapshot::Vacant { generation } => Slot {
                        generation,
                        value: None,
                    },
                    ArenaSlotSnapshot::Occupied { generation, value } => Slot {
                        generation,
                        value: Some(value),
                    },
                })
                .collect(),
            free: snapshot.free,
            marker: PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArenaError, ArenaSlotRef, ArenaSlotSnapshot, DenseArena, EntityId, GenerationalArena,
        GenerationalArenaSnapshot,
    };

    #[derive(Debug, PartialEq, Eq)]
    enum TestKey {}

    #[test]
    fn dense_ids_follow_insertion_order() {
        let mut arena = DenseArena::<TestKey, _>::new();
        let first = arena.insert("first").expect("first ID");
        let second = arena.insert("second").expect("second ID");

        assert_eq!(first.index(), 0);
        assert_eq!(second.index(), 1);
        assert_eq!(arena.get(second), Some(&"second"));
        let snapshot = arena.values().to_vec();
        assert!(arena.rollback_append(first).is_err());
        assert!(
            arena
                .rollback_append(super::DenseId::from_index(u32::MAX))
                .is_err()
        );
        assert_eq!(arena.values(), snapshot.as_slice());
        assert_eq!(arena.rollback_append(second), Ok("second"));
        assert_eq!(arena.insert("replacement"), Ok(second));
        assert_eq!(arena.get(first), Some(&"first"));
    }

    #[test]
    fn removal_rejects_stale_ids() {
        let mut arena = GenerationalArena::<TestKey, _>::new();
        let old = arena.insert("old").expect("old ID");
        assert_eq!(arena.remove(old), Ok("old"));
        let current = arena.insert("current").expect("current ID");

        assert_eq!(old.slot, current.slot);
        assert_eq!(old.generation + 1, current.generation);
        assert_eq!(arena.remove(old), Err(ArenaError::StaleId));
        assert_eq!(arena.get(current), Some(&"current"));
    }

    #[test]
    fn rollback_restores_appended_and_reused_insertions() {
        let mut arena = GenerationalArena::<TestKey, _>::new();
        let first = arena.insert("first").expect("first ID");
        let before_append = arena.snapshot();
        let appended = arena.insert("appended").expect("appended ID");
        assert_eq!(arena.rollback_insert(appended), Ok("appended"));
        assert_eq!(arena.snapshot(), before_append);

        arena.remove(first).expect("remove first");
        let before_reuse = arena.snapshot();
        let reused = arena.insert("reused").expect("reused ID");
        assert_eq!(arena.rollback_insert(reused), Ok("reused"));
        assert_eq!(arena.snapshot(), before_reuse);
    }

    #[test]
    fn rollback_restores_removal_without_advancing_generation() {
        let mut arena = GenerationalArena::<TestKey, _>::new();
        let first = arena.insert("first").expect("first ID");
        let before = arena.snapshot();
        let removed = arena.remove(first).expect("remove first");
        arena
            .rollback_remove(first, removed)
            .expect("rollback removal");

        assert_eq!(arena.snapshot(), before);
        assert_eq!(arena.get(first), Some(&"first"));
    }

    #[test]
    fn snapshot_preserves_future_allocation() {
        let mut arena = GenerationalArena::<TestKey, _>::new();
        let first = arena.insert(1).expect("first");
        let second = arena.insert(2).expect("second");
        arena.remove(first).expect("remove first");
        arena.remove(second).expect("remove second");

        let mut restored = GenerationalArena::<TestKey, _>::from_snapshot(arena.snapshot())
            .expect("valid snapshot");
        let expected = arena.insert(3).expect("expected allocation");
        let actual = restored.insert(3).expect("restored allocation");

        assert_eq!(expected, actual);
        assert_eq!(arena.snapshot(), restored.snapshot());
    }

    #[test]
    fn allocation_prediction_follows_the_free_stack() {
        let mut arena = GenerationalArena::<TestKey, _>::new();
        let first = arena.insert(10).expect("first");
        let second = arena.insert(20).expect("second");
        arena.remove(first).expect("remove first");

        assert_eq!(
            arena.next_ids(2).expect("predicted IDs"),
            vec![
                EntityId::from_parts(first.slot, first.generation + 1),
                EntityId::from_parts(second.slot + 1, 1),
            ]
        );
    }

    #[test]
    fn invalid_snapshot_allocator_states_are_rejected() {
        for slots in [
            vec![ArenaSlotSnapshot::Occupied {
                generation: 0,
                value: 1,
            }],
            vec![ArenaSlotSnapshot::Vacant { generation: 0 }],
        ] {
            assert_eq!(
                GenerationalArena::<TestKey, _>::from_snapshot(GenerationalArenaSnapshot {
                    slots,
                    free: vec![0],
                }),
                Err(ArenaError::InvalidSnapshot("slot generation is zero"))
            );
        }

        let invalid = [
            (
                vec![ArenaSlotSnapshot::Vacant { generation: 1 }],
                vec![0, 0],
                "duplicate free slot",
            ),
            (
                vec![ArenaSlotSnapshot::Occupied {
                    generation: 1,
                    value: 1,
                }],
                vec![0],
                "free slot is occupied",
            ),
            (
                vec![ArenaSlotSnapshot::Vacant { generation: 1 }],
                vec![1],
                "free slot is out of bounds",
            ),
            (
                vec![ArenaSlotSnapshot::Vacant { generation: 1 }],
                vec![],
                "vacant slot is not free",
            ),
        ];
        for (slots, free, reason) in invalid {
            assert_eq!(
                GenerationalArena::<TestKey, _>::from_snapshot(GenerationalArenaSnapshot {
                    slots,
                    free,
                }),
                Err(ArenaError::InvalidSnapshot(reason))
            );
        }
        assert_eq!(
            EntityId::<TestKey>::try_from_parts(7, 0),
            Err(ArenaError::InvalidSnapshot("entity generation is zero"))
        );
    }

    #[test]
    fn oversized_prediction_fails_before_allocation() {
        let mut arena = GenerationalArena::<TestKey, u8>::new();
        assert_eq!(
            arena.next_ids(usize::MAX),
            Err(ArenaError::CapacityExceeded)
        );
        arena.insert(1).expect("within configured limit");
        assert_eq!(
            arena.next_ids_with_limit(1, 1),
            Err(ArenaError::CapacityExceeded)
        );
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn borrowed_slots_do_not_require_clone() {
        struct NotClone(u8);

        let mut arena = GenerationalArena::<TestKey, _>::new();
        arena.insert(NotClone(7)).expect("insert");
        let Some(ArenaSlotRef::Occupied {
            generation: 1,
            value,
        }) = arena.slots().next()
        else {
            panic!("occupied slot");
        };
        assert_eq!(value.0, 7);
        assert!(arena.free_stack().is_empty());
    }
}
