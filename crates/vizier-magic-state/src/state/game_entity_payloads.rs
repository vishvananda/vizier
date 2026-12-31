//! Dense entity payloads shared in small fixed-size chunks across state previews and forks.
use std::sync::Arc;

const CHUNK_SIZE: usize = 4;

#[derive(Debug)]
struct PayloadChunk<T> {
    slots: [Option<T>; CHUNK_SIZE],
    len: u8,
}

impl<T> PayloadChunk<T> {
    #[inline]
    fn new_with(first: T) -> Self {
        Self {
            slots: [Some(first), None, None, None],
            len: 1,
        }
    }

    #[inline]
    fn get(&self, offset: usize) -> Option<&T> {
        self.slots.get(offset)?.as_ref()
    }

    #[inline]
    fn get_mut(&mut self, offset: usize) -> Option<&mut T> {
        self.slots.get_mut(offset)?.as_mut()
    }

    #[inline]
    fn last(&self) -> Option<&T> {
        let len = usize::from(self.len);
        (len > 0).then(|| self.slots[len - 1].as_ref()).flatten()
    }

    #[inline]
    fn push(&mut self, value: T) {
        let idx = usize::from(self.len);
        self.slots[idx] = Some(value);
        self.len += 1;
    }

    #[inline]
    fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        self.slots[usize::from(self.len)].take()
    }

    #[inline]
    fn iter(&self) -> impl Iterator<Item = &T> {
        self.slots[..usize::from(self.len)]
            .iter()
            .filter_map(Option::as_ref)
    }
}

impl<T: Clone> Clone for PayloadChunk<T> {
    #[inline]
    fn clone(&self) -> Self {
        let len = self.len;
        let slots = std::array::from_fn(|idx| {
            if idx < usize::from(len) {
                self.slots[idx].clone()
            } else {
                None
            }
        });
        Self { slots, len }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Payloads<T> {
    chunks: Option<Arc<Vec<Arc<PayloadChunk<T>>>>>,
    len: usize,
}

impl<T> Payloads<T> {
    #[inline]
    pub(super) const fn new() -> Self {
        Self {
            chunks: None,
            len: 0,
        }
    }

    #[inline]
    pub(super) const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(super) const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    fn chunks_slice(&self) -> &[Arc<PayloadChunk<T>>] {
        self.chunks.as_deref().map_or(&[], Vec::as_slice)
    }

    #[inline]
    pub(super) fn get(&self, index: usize) -> Option<&T> {
        self.chunks_slice()
            .get(index / CHUNK_SIZE)?
            .get(index % CHUNK_SIZE)
    }

    #[inline]
    pub(super) fn last(&self) -> Option<&T> {
        self.chunks_slice().last()?.last()
    }

    #[inline]
    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        self.chunks_slice().iter().flat_map(|chunk| chunk.iter())
    }
}

impl<T: Clone> Payloads<T> {
    #[inline]
    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        let chunks = Arc::make_mut(self.chunks.as_mut()?);
        Arc::make_mut(&mut chunks[index / CHUNK_SIZE]).get_mut(index % CHUNK_SIZE)
    }

    #[inline]
    pub(super) fn push(&mut self, value: T) {
        let chunks = Arc::make_mut(self.chunks.get_or_insert_with(|| Arc::new(Vec::new())));
        if self.len.is_multiple_of(CHUNK_SIZE) {
            chunks.push(Arc::new(PayloadChunk::new_with(value)));
        } else {
            Arc::make_mut(chunks.last_mut().expect("chunk for insertion")).push(value);
        }
        self.len += 1;
    }

    #[inline]
    pub(super) fn swap_remove(&mut self, index: usize) -> T {
        assert!(index < self.len, "payload index in bounds");
        let last = self.pop_last();
        if index == self.len {
            last
        } else {
            std::mem::replace(self.get_mut(index).expect("occupied payload"), last)
        }
    }

    /// Removes the element at `index` by moving the last element into its
    /// slot, discarding the removed value without cloning it when its chunk
    /// is shared.
    #[inline]
    pub(super) fn swap_remove_discard(&mut self, index: usize) {
        assert!(index < self.len, "payload index in bounds");
        if index + 1 == self.len {
            self.pop_last_discard();
            return;
        }
        let last = self.pop_last();
        let chunks = Arc::make_mut(self.chunks.as_mut().expect("occupied payloads"));
        let chunk_arc = &mut chunks[index / CHUNK_SIZE];
        let offset = index % CHUNK_SIZE;
        if let Some(chunk) = Arc::get_mut(chunk_arc) {
            chunk.slots[offset] = Some(last);
        } else {
            let len = chunk_arc.len;
            let mut last = Some(last);
            let slots = std::array::from_fn(|slot_idx| {
                if slot_idx == offset {
                    last.take()
                } else if slot_idx < usize::from(len) {
                    chunk_arc.slots[slot_idx].clone()
                } else {
                    None
                }
            });
            *chunk_arc = Arc::new(PayloadChunk { slots, len });
        }
    }

    #[inline]
    fn pop_last(&mut self) -> T {
        let last = {
            let chunks = Arc::make_mut(self.chunks.as_mut().expect("occupied payloads"));
            let last_len = chunks.last().expect("occupied payloads").len;
            let last = if last_len == 1 {
                let popped = chunks.pop().expect("occupied final chunk");
                match Arc::try_unwrap(popped) {
                    Ok(mut chunk) => chunk.slots[0].take().expect("singleton chunk slot"),
                    Err(shared) => shared.slots[0]
                        .as_ref()
                        .expect("singleton chunk slot")
                        .clone(),
                }
            } else {
                Arc::make_mut(chunks.last_mut().expect("occupied payloads"))
                    .pop()
                    .expect("occupied final chunk")
            };
            self.len -= 1;
            last
        };
        if self.len == 0 {
            self.chunks = None;
        }
        last
    }

    #[inline]
    fn pop_last_discard(&mut self) {
        {
            let chunks = Arc::make_mut(self.chunks.as_mut().expect("occupied payloads"));
            let last_chunk = chunks.last_mut().expect("occupied payloads");
            if last_chunk.len == 1 {
                chunks.pop();
            } else if let Some(chunk) = Arc::get_mut(last_chunk) {
                let _ = chunk.pop();
            } else {
                let new_len = last_chunk.len - 1;
                let slots = std::array::from_fn(|slot_idx| {
                    if slot_idx < usize::from(new_len) {
                        last_chunk.slots[slot_idx].clone()
                    } else {
                        None
                    }
                });
                *last_chunk = Arc::new(PayloadChunk {
                    slots,
                    len: new_len,
                });
            }
            self.len -= 1;
        }
        if self.len == 0 {
            self.chunks = None;
        }
    }
}

impl<T> std::ops::Index<usize> for Payloads<T> {
    type Output = T;

    fn index(&self, index: usize) -> &T {
        self.get(index).expect("payload index in bounds")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Debug)]
    struct Counted {
        value: usize,
        clones: Arc<AtomicUsize>,
    }

    impl Clone for Counted {
        fn clone(&self) -> Self {
            self.clones.fetch_add(1, Ordering::Relaxed);
            Self {
                value: self.value,
                clones: Arc::clone(&self.clones),
            }
        }
    }

    #[test]
    fn forks_copy_only_changed_chunks_and_preserve_the_parent() {
        let clones = Arc::new(AtomicUsize::new(0));
        let mut parent = Payloads::new();
        for value in 0..CHUNK_SIZE * 4 {
            parent.push(Counted {
                value,
                clones: Arc::clone(&clones),
            });
        }
        let mut fork = parent.clone();
        assert_eq!(clones.load(Ordering::Relaxed), 0);
        fork.get_mut(1).unwrap().value = 100;
        assert_eq!(clones.load(Ordering::Relaxed), CHUNK_SIZE);
        fork.get_mut(2).unwrap().value = 200;
        assert_eq!(clones.load(Ordering::Relaxed), CHUNK_SIZE);
        let removed = fork.swap_remove(CHUNK_SIZE + 1);
        assert_eq!(removed.value, CHUNK_SIZE + 1);
        assert_eq!(fork[CHUNK_SIZE + 1].value, CHUNK_SIZE * 4 - 1);
        assert_eq!(clones.load(Ordering::Relaxed), CHUNK_SIZE * 3);
        assert_eq!(parent.len(), CHUNK_SIZE * 4);
        for index in 0..parent.len() {
            assert_eq!(parent[index].value, index);
        }
    }

    #[test]
    fn swap_remove_empties_payloads_and_allows_refill() {
        let mut payloads = Payloads::new();
        payloads.push(7_usize);
        assert_eq!(payloads.swap_remove(0), 7);
        assert!(payloads.is_empty());
        assert_eq!(payloads.last(), None);
        payloads.push(9);
        assert_eq!(payloads.last(), Some(&9));
    }

    #[test]
    fn swap_removal_and_regrowth_match_a_dense_vector() {
        let mut payloads = Payloads::new();
        let mut reference = Vec::new();
        for cycle in 0..3 {
            for value in 0..=CHUNK_SIZE * 3 {
                payloads.push(value + cycle * 100);
                reference.push(value + cycle * 100);
            }
            let parent = payloads.clone();
            let mut discarded = parent.clone();
            while !reference.is_empty() {
                let index = reference.len() / 3;
                assert_eq!(payloads.swap_remove(index), reference.swap_remove(index));
                discarded.swap_remove_discard(index);
                assert_eq!(payloads.len(), reference.len());
                assert_eq!(discarded.len(), reference.len());
                assert!(discarded.iter().eq(&reference));
                for (index, value) in reference.iter().enumerate() {
                    assert_eq!(payloads[index], *value);
                }
                assert!(payloads.get(payloads.len()).is_none());
            }
            assert!(payloads.is_empty());
            assert!(discarded.is_empty());
            for index in 0..parent.len() {
                assert_eq!(parent[index], index + cycle * 100);
            }
        }
    }
}
