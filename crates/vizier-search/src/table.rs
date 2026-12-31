use vizier_core::Hash256;

use super::SearchScore;

#[derive(Clone, Copy)]
pub(super) enum Bound {
    Exact,
    Lower,
    Upper,
}

#[derive(Clone)]
pub(super) struct Entry<A> {
    pub key: Hash256,
    pub depth: u16,
    pub score: SearchScore,
    pub bound: Bound,
    /// The exact outcome of a subtree of terminal leaves; valid at any depth.
    pub proven: bool,
    pub best: Option<A>,
}

/// Direct-mapped and bounded: collisions lose a cache entry, never correctness.
pub(super) struct Table<A> {
    capacity: usize,
    entries: Vec<Option<Entry<A>>>,
}

impl<A: Clone> Table<A> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Vec::new(),
        }
    }

    pub fn get(&self, key: Hash256) -> Option<&Entry<A>> {
        if self.entries.is_empty() {
            return None;
        }
        self.slot(key)
            .and_then(|slot| self.entries[slot].as_ref())
            .filter(|entry| entry.key == key)
    }

    pub fn insert(&mut self, entry: Entry<A>) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.is_empty() {
            self.entries = vec![None; self.capacity];
        }
        if let Some(slot) = self.slot(entry.key) {
            self.entries[slot] = Some(entry);
        }
    }

    fn slot(&self, key: Hash256) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        let mixed = key.0.as_chunks::<8>().0.iter().fold(0_u64, |hash, chunk| {
            hash.rotate_left(13) ^ u64::from_le_bytes(*chunk)
        });
        let capacity = u64::try_from(self.entries.len()).expect("bounded table");
        Some(usize::try_from(mixed % capacity).expect("bounded slot"))
    }
}
