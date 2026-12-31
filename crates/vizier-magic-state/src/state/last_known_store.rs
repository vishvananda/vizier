//! Immutable information snapshots backed by chunked copy-on-write pages and
//! a small delta index overlay so forked search transitions never deep-clone
//! prior snapshots or the full object-to-snapshot map.

use std::collections::BTreeMap;
use std::sync::Arc;

use smallvec::SmallVec;
use vizier_core::{ArenaError, DenseArena, ObjectId};

use super::{LastKnownId, LastKnownKey, LastKnownState};

const CHUNK_SIZE: usize = 4;
const DELTA_FLUSH_THRESHOLD: usize = 16;

type SnapshotChunk = SmallVec<[Arc<LastKnownState>; CHUNK_SIZE]>;
type PreviousChunk = SmallVec<[Option<LastKnownId>; CHUNK_SIZE]>;

#[derive(Debug, Clone, Default)]
pub struct LastKnownStore {
    chunks: Vec<Arc<SnapshotChunk>>,
    len: usize,
    base_latest: Arc<BTreeMap<ObjectId, LastKnownId>>,
    delta_latest: Vec<(ObjectId, LastKnownId)>,
    previous_chunks: Vec<Arc<PreviousChunk>>,
}

impl PartialEq for LastKnownStore {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        self.chunks.iter().zip(&other.chunks).all(|(a, b)| {
            Arc::ptr_eq(a, b)
                || (a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| Arc::ptr_eq(x, y) || x == y))
        })
    }
}

impl Eq for LastKnownStore {}

impl From<DenseArena<LastKnownKey, LastKnownState>> for LastKnownStore {
    fn from(values: DenseArena<LastKnownKey, LastKnownState>) -> Self {
        let mut store = Self::new();
        let mut latest = BTreeMap::new();
        for (id, snapshot) in values.iter() {
            let prev = latest.insert(snapshot.object.id, id);
            store.push_raw(snapshot.clone(), prev);
        }
        store.base_latest = Arc::new(latest);
        store
    }
}

impl LastKnownStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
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

    #[must_use]
    #[inline]
    pub fn get(&self, id: LastKnownId) -> Option<&LastKnownState> {
        self.get_index(id.index() as usize)
    }

    #[must_use]
    #[inline]
    pub fn get_index(&self, index: usize) -> Option<&LastKnownState> {
        if index >= self.len {
            return None;
        }
        self.chunks
            .get(index / CHUNK_SIZE)?
            .get(index % CHUNK_SIZE)
            .map(Arc::as_ref)
    }

    pub fn values(&self) -> impl Iterator<Item = &LastKnownState> {
        self.chunks
            .iter()
            .flat_map(|chunk| chunk.iter().map(Arc::as_ref))
    }

    pub fn iter(&self) -> impl Iterator<Item = (LastKnownId, &LastKnownState)> {
        self.values().enumerate().map(|(idx, val)| {
            (
                LastKnownId::from_index(
                    u32::try_from(idx).expect("insertion checks the index fits in u32"),
                ),
                val,
            )
        })
    }

    pub fn next_ids(&self, count: usize) -> Result<Vec<LastKnownId>, ArenaError> {
        let mut ids = Vec::with_capacity(count);
        for offset in 0..count {
            let index = self
                .len
                .checked_add(offset)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or(ArenaError::CapacityExceeded)?;
            ids.push(LastKnownId::from_index(index));
        }
        Ok(ids)
    }

    pub fn record(&self) -> DenseArena<LastKnownKey, LastKnownState> {
        let mut arena = DenseArena::new();
        for snapshot in self.values() {
            arena
                .insert(snapshot.clone())
                .expect("last-known record density");
        }
        arena
    }

    #[must_use]
    #[inline]
    pub fn latest_for(&self, object: ObjectId) -> Option<LastKnownId> {
        for &(key, id) in self.delta_latest.iter().rev() {
            if key == object {
                return Some(id);
            }
        }
        self.base_latest.get(&object).copied()
    }

    fn push_raw(&mut self, value: LastKnownState, prev: Option<LastKnownId>) {
        if self.len.is_multiple_of(CHUNK_SIZE) {
            self.chunks.push(Arc::new(SmallVec::new()));
            self.previous_chunks.push(Arc::new(SmallVec::new()));
        }
        Arc::make_mut(self.chunks.last_mut().expect("snapshot chunk")).push(Arc::new(value));
        Arc::make_mut(self.previous_chunks.last_mut().expect("previous chunk")).push(prev);
        self.len += 1;
    }

    fn flush_delta(&mut self) {
        if self.delta_latest.is_empty() {
            return;
        }
        let map = Arc::make_mut(&mut self.base_latest);
        for (object, id) in self.delta_latest.drain(..) {
            map.insert(object, id);
        }
    }

    pub fn insert(&mut self, value: LastKnownState) -> Result<LastKnownId, ArenaError> {
        let index = u32::try_from(self.len).map_err(|_| ArenaError::CapacityExceeded)?;
        let id = LastKnownId::from_index(index);
        let object = value.object.id;
        let prev = self.latest_for(object);
        self.push_raw(value, prev);
        self.delta_latest.push((object, id));
        if self.delta_latest.len() >= DELTA_FLUSH_THRESHOLD {
            self.flush_delta();
        }
        Ok(id)
    }

    pub fn rollback_append(&mut self, id: LastKnownId) -> Result<LastKnownState, ArenaError> {
        let expected = self.len.checked_sub(1).ok_or(ArenaError::Vacant)?;
        if id.index() as usize != expected {
            return Err(ArenaError::InvalidSnapshot(
                "rollback_append requires the last appended id",
            ));
        }
        let value = Arc::unwrap_or_clone(
            Arc::make_mut(self.chunks.last_mut().expect("occupied chunk"))
                .pop()
                .expect("occupied chunk element"),
        );
        let prev = Arc::make_mut(
            self.previous_chunks
                .last_mut()
                .expect("occupied prev chunk"),
        )
        .pop()
        .expect("occupied prev element");
        self.len -= 1;
        if self.len.is_multiple_of(CHUNK_SIZE) {
            self.chunks.pop();
            self.previous_chunks.pop();
        }
        if self
            .delta_latest
            .last()
            .is_some_and(|&(obj, last_id)| obj == value.object.id && last_id == id)
        {
            self.delta_latest.pop();
        } else {
            self.flush_delta();
            let map = Arc::make_mut(&mut self.base_latest);
            match prev {
                Some(previous) => {
                    map.insert(value.object.id, previous);
                }
                None => {
                    map.remove(&value.object.id);
                }
            }
        }
        Ok(value)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn edit(&mut self, id: LastKnownId, edit: impl FnOnce(&mut LastKnownState)) {
        let index = id.index() as usize;
        let entry = Arc::make_mut(
            Arc::make_mut(&mut self.chunks[index / CHUNK_SIZE])
                .get_mut(index % CHUNK_SIZE)
                .expect("test snapshot"),
        );
        edit(entry);
        // Test corruption may change identity, not only presentation fields.
        let arena = self.record();
        *self = Self::from(arena);
    }
}
