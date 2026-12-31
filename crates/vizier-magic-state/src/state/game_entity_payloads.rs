//! Dense entity payloads shared in small chunks across state previews and forks.
use std::sync::Arc;

use smallvec::SmallVec;

const CHUNK_SIZE: usize = 4;

#[derive(Debug)]
struct PayloadChunk<T>(SmallVec<[T; CHUNK_SIZE]>);

impl<T: Clone> Clone for PayloadChunk<T> {
    #[inline]
    fn clone(&self) -> Self {
        let mut out = SmallVec::new();
        for item in self.0.iter() {
            out.push(item.clone());
        }
        Self(out)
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
            .0
            .get(index % CHUNK_SIZE)
    }

    #[inline]
    pub(super) fn last(&self) -> Option<&T> {
        self.chunks_slice().last()?.0.last()
    }

    #[inline]
    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        self.chunks_slice()
            .iter()
            .flat_map(|chunk| chunk.0.iter())
    }
}

impl<T: Clone> Payloads<T> {
    #[inline]
    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        let chunks = Arc::make_mut(self.chunks.as_mut()?);
        Arc::make_mut(&mut chunks[index / CHUNK_SIZE])
            .0
            .get_mut(index % CHUNK_SIZE)
    }

    #[inline]
    pub(super) fn push(&mut self, value: T) {
        let chunks = Arc::make_mut(self.chunks.get_or_insert_with(|| Arc::new(Vec::new())));
        if self.len.is_multiple_of(CHUNK_SIZE) {
            let mut chunk = SmallVec::new();
            chunk.push(value);
            chunks.push(Arc::new(PayloadChunk(chunk)));
        } else {
            Arc::make_mut(chunks.last_mut().expect("chunk for insertion"))
                .0
                .push(value);
        }
        self.len += 1;
    }

    #[inline]
    pub(super) fn swap_remove(&mut self, index: usize) -> T {
        assert!(index < self.len, "payload index in bounds");
        let last = {
            let chunks = Arc::make_mut(self.chunks.as_mut().expect("occupied payloads"));
            let last = Arc::make_mut(chunks.last_mut().expect("occupied payloads"))
                .0
                .pop()
                .expect("occupied final chunk");
            self.len -= 1;
            if self.len.is_multiple_of(CHUNK_SIZE) {
                chunks.pop();
            }
            last
        };
        if self.len == 0 {
            self.chunks = None;
        }
        if index == self.len {
            last
        } else {
            std::mem::replace(self.get_mut(index).expect("occupied payload"), last)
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
    fn swap_removal_and_regrowth_match_a_dense_vector() {
        let mut payloads = Payloads::new();
        let mut reference = Vec::new();
        for cycle in 0..3 {
            for value in 0..=CHUNK_SIZE * 3 {
                payloads.push(value + cycle * 100);
                reference.push(value + cycle * 100);
            }
            let parent = payloads.clone();
            while !reference.is_empty() {
                let index = reference.len() / 3;
                assert_eq!(payloads.swap_remove(index), reference.swap_remove(index));
                assert_eq!(payloads.len(), reference.len());
                for (index, value) in reference.iter().enumerate() {
                    assert_eq!(payloads[index], *value);
                }
                assert!(payloads.get(payloads.len()).is_none());
            }
            assert!(payloads.is_empty());
            for index in 0..parent.len() {
                assert_eq!(parent[index], index + cycle * 100);
            }
        }
    }
}
