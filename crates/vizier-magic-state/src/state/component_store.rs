//! Chunked copy-on-write storage for match card components so zone changes
//! updating one component's `current_object` copy at most one 8-element chunk
//! instead of every card in both 60-card decks.

use std::sync::Arc;

use vizier_core::{ArenaError, DenseArena};

use super::{CardComponentId, CardComponentKey, CardComponentState};

const CHUNK_SIZE: usize = 8;

#[derive(Debug, Clone, Default)]
pub struct ComponentStore {
    chunks: Vec<Arc<Vec<CardComponentState>>>,
    len: usize,
    has_designations: bool,
}

impl PartialEq for ComponentStore {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.values().eq(other.values())
    }
}

impl Eq for ComponentStore {}

impl From<DenseArena<CardComponentKey, CardComponentState>> for ComponentStore {
    fn from(arena: DenseArena<CardComponentKey, CardComponentState>) -> Self {
        let mut store = Self::new();
        for (_, component) in arena.iter() {
            store
                .insert(component.clone())
                .expect("valid dense component arena");
        }
        store
    }
}

impl ComponentStore {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            len: 0,
            has_designations: false,
        }
    }

    #[must_use]
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// True if any stored component may carry non-empty designations.
    #[must_use]
    #[inline]
    pub const fn has_designations(&self) -> bool {
        self.has_designations
    }

    #[must_use]
    #[inline]
    pub fn get(&self, id: CardComponentId) -> Option<&CardComponentState> {
        self.get_index(id.index() as usize)
    }

    #[must_use]
    #[inline]
    pub fn get_index(&self, index: usize) -> Option<&CardComponentState> {
        if index >= self.len {
            return None;
        }
        self.chunks.get(index / CHUNK_SIZE)?.get(index % CHUNK_SIZE)
    }

    #[inline]
    pub fn get_mut(&mut self, id: CardComponentId) -> Option<&mut CardComponentState> {
        let index = id.index() as usize;
        if index >= self.len {
            return None;
        }
        // Conservative: a mutable borrow could add designations unless callers
        // use `set_current_object`.
        self.has_designations = true;
        Arc::make_mut(&mut self.chunks[index / CHUNK_SIZE]).get_mut(index % CHUNK_SIZE)
    }

    /// Updates `current_object` for `id` without marking `has_designations`,
    /// copying only its 8-element chunk.
    #[inline]
    pub fn update_current_object(
        &mut self,
        id: CardComponentId,
        expected: Option<vizier_core::ObjectId>,
        next: Option<vizier_core::ObjectId>,
    ) -> Result<(), bool> {
        let index = id.index() as usize;
        if index >= self.len {
            return Err(false);
        }
        let current = self.chunks[index / CHUNK_SIZE][index % CHUNK_SIZE].current_object;
        if current != expected {
            return Err(true);
        }
        if current == next {
            return Ok(());
        }
        Arc::make_mut(&mut self.chunks[index / CHUNK_SIZE])[index % CHUNK_SIZE].current_object =
            next;
        Ok(())
    }

    pub fn insert(&mut self, value: CardComponentState) -> Result<CardComponentId, ArenaError> {
        self.insert_with(|_| value)
    }

    pub fn insert_with(
        &mut self,
        build: impl FnOnce(CardComponentId) -> CardComponentState,
    ) -> Result<CardComponentId, ArenaError> {
        let index = u32::try_from(self.len).map_err(|_| ArenaError::CapacityExceeded)?;
        let id = CardComponentId::from_index(index);
        let value = build(id);
        if !value.designations.is_empty() {
            self.has_designations = true;
        }
        if self.len.is_multiple_of(CHUNK_SIZE) {
            self.chunks.push(Arc::new(Vec::with_capacity(CHUNK_SIZE)));
        }
        Arc::make_mut(self.chunks.last_mut().expect("chunk for component")).push(value);
        self.len += 1;
        Ok(id)
    }

    pub fn next_ids(&self, count: usize) -> Result<Vec<CardComponentId>, ArenaError> {
        let mut ids = Vec::with_capacity(count);
        for offset in 0..count {
            let index = self
                .len
                .checked_add(offset)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or(ArenaError::CapacityExceeded)?;
            ids.push(CardComponentId::from_index(index));
        }
        Ok(ids)
    }

    pub fn values(&self) -> impl Iterator<Item = &CardComponentState> {
        self.chunks.iter().flat_map(|chunk| chunk.iter())
    }

    pub fn iter(&self) -> impl Iterator<Item = (CardComponentId, &CardComponentState)> {
        self.values().enumerate().map(|(idx, val)| {
            (
                CardComponentId::from_index(
                    u32::try_from(idx).expect("insertion checks the index fits in u32"),
                ),
                val,
            )
        })
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (CardComponentId, &mut CardComponentState)> {
        self.has_designations = true;
        self.chunks
            .iter_mut()
            .flat_map(|chunk| Arc::make_mut(chunk).iter_mut())
            .enumerate()
            .map(|(idx, val)| {
                (
                    CardComponentId::from_index(
                        u32::try_from(idx).expect("insertion checks the index fits in u32"),
                    ),
                    val,
                )
            })
    }

    pub fn record(&self) -> DenseArena<CardComponentKey, CardComponentState> {
        let mut arena = DenseArena::new();
        for component in self.values() {
            arena
                .insert(component.clone())
                .expect("component record density");
        }
        arena
    }
}
