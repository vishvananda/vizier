//! Shared catalog rows. Appends copy a bounded tail, never a large base.
//! Arbitrary authoring mutations explicitly materialize a contiguous table.
use std::ops::{Index, IndexMut};
use std::sync::{Arc, Weak};

#[path = "catalog_table_iter.rs"]
mod iterator;
pub use iterator::Iter;
#[path = "catalog_table_sparse.rs"]
mod sparse;
pub use sparse::{CatalogTableError, Indices};

const COPY_TAIL_LIMIT: usize = 1024;

#[derive(Clone)]
struct Chunk<T> {
    start: usize,
    rows: Arc<Vec<T>>,
}

struct Storage<T> {
    chunks: Vec<Chunk<T>>,
    len: usize,
    // Present only for sparse tables; physical rows stay compact.
    indices: Option<Arc<Vec<usize>>>,
    // O(len) open-addressed lookup table for sparse `indices`, never sized by max ID.
    sparse_map: Option<Arc<sparse::SparseIndexMap>>,
}

impl<T: Clone> Clone for Storage<T> {
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            len: self.len,
            indices: self.indices.clone(),
            sparse_map: self.sparse_map.clone(),
        }
    }
}

pub struct CatalogTable<T> {
    storage: Arc<Storage<T>>,
    // Identity evidence must not retain the parent's row payloads.
    prefix: Option<Weak<Storage<T>>>,
}

#[derive(Debug, Clone)]
pub(crate) struct TableIdentity<T>(Weak<Storage<T>>);
impl<T> Default for TableIdentity<T> {
    fn default() -> Self {
        Self(Weak::new())
    }
}
impl<T> TableIdentity<T> {
    pub(crate) fn matches(&self, table: &CatalogTable<T>) -> bool {
        self.0.ptr_eq(&Arc::downgrade(&table.storage))
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for CatalogTable<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_dense() {
            formatter.debug_list().entries(self).finish()
        } else {
            formatter.debug_map().entries(self.indexed()).finish()
        }
    }
}
impl<T: PartialEq> PartialEq for CatalogTable<T> {
    fn eq(&self, other: &Self) -> bool {
        self.shares_storage(other)
            || (self.len() == other.len() && self.indexed().eq(other.indexed()))
    }
}
impl<T: Eq> Eq for CatalogTable<T> {}
impl<T> Clone for CatalogTable<T> {
    fn clone(&self) -> Self {
        Self {
            storage: Arc::clone(&self.storage),
            prefix: self.prefix.clone(),
        }
    }
}
impl<T> Default for CatalogTable<T> {
    fn default() -> Self {
        Vec::new().into()
    }
}
impl<T> From<Vec<T>> for CatalogTable<T> {
    fn from(rows: Vec<T>) -> Self {
        Self::from_rows(rows, None)
    }
}
impl<T> CatalogTable<T> {
    fn from_rows(rows: Vec<T>, indices: Option<Arc<Vec<usize>>>) -> Self {
        let sparse_map = indices
            .as_deref()
            .map(|ids| Arc::new(sparse::SparseIndexMap::build(ids)));
        Self {
            storage: Arc::new(Storage {
                len: rows.len(),
                indices,
                sparse_map,
                chunks: vec![Chunk {
                    start: 0,
                    rows: Arc::new(rows),
                }],
            }),
            prefix: None,
        }
    }
    /// Number of resident rows, not the upper bound of the definition IDs.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.storage.len
    }
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    #[must_use]
    pub fn iter(&self) -> Iter<'_, T> {
        Iter::new(&self.storage.chunks, self.len())
    }
    #[inline]
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&T> {
        let pos = match &self.storage.sparse_map {
            None => index,
            Some(map) => map.get(index)?,
        };
        self.row_at(pos)
    }
    #[inline]
    fn row_at(&self, index: usize) -> Option<&T> {
        let first = &self.storage.chunks[0];
        if index < first.rows.len() {
            return first.rows.get(index);
        }
        self.row_at_slow(index)
    }
    #[cold]
    #[inline(never)]
    fn row_at_slow(&self, index: usize) -> Option<&T> {
        if index >= self.len() {
            return None;
        }
        let chunk = self
            .storage
            .chunks
            .partition_point(|chunk| chunk.start <= index)
            - 1;
        let chunk = &self.storage.chunks[chunk];
        chunk.rows.get(index - chunk.start)
    }
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.iter().next()
    }
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.iter().next_back()
    }
    pub(crate) fn identity(&self) -> TableIdentity<T> {
        TableIdentity(Arc::downgrade(&self.storage))
    }
    pub(crate) fn shares_storage(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.storage, &other.storage)
    }
}
impl<T: Clone> CatalogTable<T> {
    #[must_use]
    pub fn to_vec(&self) -> Vec<T> {
        self.iter().cloned().collect()
    }
    fn as_mut_vec(&mut self) -> &mut Vec<T> {
        self.prefix = None;
        let storage = Arc::make_mut(&mut self.storage);
        if storage.chunks.len() != 1 {
            let rows = std::mem::take(&mut storage.chunks)
                .into_iter()
                .flat_map(|chunk| Arc::unwrap_or_clone(chunk.rows))
                .collect();
            storage.chunks = vec![Chunk {
                start: 0,
                rows: Arc::new(rows),
            }];
        }
        Arc::make_mut(&mut storage.chunks[0].rows)
    }
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        self.as_mut_vec()
    }
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.as_mut_vec().iter_mut()
    }
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        let position = self.position(index)?;
        self.as_mut_vec().get_mut(position)
    }
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.as_mut_vec().last_mut()
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn truncate(&mut self, len: usize) {
        self.as_mut_vec().truncate(len);
        let storage = Arc::make_mut(&mut self.storage);
        storage.len = storage.chunks[0].rows.len();
        if let Some(indices) = &mut storage.indices {
            Arc::make_mut(indices).truncate(len);
            if indices.last().is_none_or(|last| *last == storage.len - 1) {
                storage.indices = None;
                storage.sparse_map = None;
            } else {
                storage.sparse_map = Some(Arc::new(sparse::SparseIndexMap::build(indices)));
            }
        }
    }
    /// Swaps the values at two definition indices.
    /// # Panics
    /// Panics if either index is absent.
    pub fn swap(&mut self, a: usize, b: usize) {
        let a = self.position(a).expect("catalog row index out of bounds");
        let b = self.position(b).expect("catalog row index out of bounds");
        self.as_mut_vec().swap(a, b);
    }
    /// Retain immutable prefix evidence; copy at most a small shared tail.
    pub fn push(&mut self, value: T) {
        let (len, rows) = self.append_tail(1);
        rows.push(value);
        *len += 1;
    }
    pub fn append(&mut self, values: &mut Vec<T>) {
        if values.is_empty() {
            return;
        }
        let count = values.len();
        let (len, rows) = self.append_tail(count);
        rows.append(values);
        *len += count;
    }
    fn append_tail(&mut self, count: usize) -> (&mut usize, &mut Vec<T>) {
        if Arc::strong_count(&self.storage) > 1 {
            self.prefix = Some(Arc::downgrade(&self.storage));
        }
        let storage = Arc::make_mut(&mut self.storage);
        if let Some(indices) = &mut storage.indices {
            let start = indices.last().copied().map_or(0, |i| i + 1);
            let end = start.checked_add(count).expect("catalog index capacity");
            Arc::make_mut(indices).extend(start..end);
            storage.sparse_map = Some(Arc::new(sparse::SparseIndexMap::build(indices)));
        }
        let last = storage.chunks.last().unwrap();
        if Arc::strong_count(&last.rows) > 1 && last.rows.len() >= COPY_TAIL_LIMIT {
            storage.chunks.push(Chunk {
                start: storage.len,
                rows: Arc::new(Vec::new()),
            });
        }
        (
            &mut storage.len,
            Arc::make_mut(&mut storage.chunks.last_mut().unwrap().rows),
        )
    }
}
impl<T: PartialEq> CatalogTable<T> {
    pub(crate) fn extends(&self, parent: &Self) -> bool {
        self.shares_storage(parent)
            || self
                .prefix
                .as_ref()
                .is_some_and(|prefix| prefix.ptr_eq(&Arc::downgrade(&parent.storage)))
            || (self.len() >= parent.len()
                && self.indexed().take(parent.len()).eq(parent.indexed()))
    }
}
impl<T> Index<usize> for CatalogTable<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("catalog row index out of bounds")
    }
}
impl<T: Clone> IndexMut<usize> for CatalogTable<T> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        self.get_mut(index)
            .expect("catalog row index out of bounds")
    }
}
impl<'a, T> IntoIterator for &'a CatalogTable<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl<'a, T: Clone> IntoIterator for &'a mut CatalogTable<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
impl<T: Clone> IntoIterator for CatalogTable<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        let storage = Arc::unwrap_or_clone(self.storage);
        storage
            .chunks
            .into_iter()
            .flat_map(|chunk| Arc::unwrap_or_clone(chunk.rows))
            .collect::<Vec<_>>()
            .into_iter()
    }
}
#[cfg(test)]
mod tests {
    use super::CatalogTable;

    #[test]
    fn edits_detach_only_the_changed_table() {
        let original = CatalogTable::from(vec![String::from("original")]);
        let mut edited = original.clone();
        assert_eq!(
            std::ptr::from_ref(original.first().unwrap()),
            std::ptr::from_ref(edited.first().unwrap()),
            "reads share row storage"
        );
        edited[0].push_str(" edited");
        edited.push(String::from("new"));
        assert_ne!(
            std::ptr::from_ref(original.first().unwrap()),
            std::ptr::from_ref(edited.first().unwrap())
        );
        assert_eq!(original.to_vec(), &["original"]);
        assert_eq!(edited.to_vec(), &["original edited", "new"]);
        assert_eq!(
            original.clone().into_iter().collect::<Vec<_>>(),
            vec!["original"]
        );
        assert_eq!(original.into_iter().collect::<Vec<_>>(), vec!["original"]);
    }
}

#[cfg(test)]
mod provenance_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Clone, Debug)]
    struct Counted {
        value: usize,
        comparisons: Arc<AtomicUsize>,
    }
    impl PartialEq for Counted {
        fn eq(&self, other: &Self) -> bool {
            self.comparisons.fetch_add(1, Ordering::Relaxed);
            self.value == other.value
        }
    }

    #[test]
    fn append_provenance_avoids_prefix_comparisons_and_mutation_discards_it() {
        let comparisons = Arc::new(AtomicUsize::new(0));
        let row = |value| Counted {
            value,
            comparisons: Arc::clone(&comparisons),
        };
        let base = CatalogTable::from((0..512).map(row).collect::<Vec<_>>());
        let mut child = base.clone();
        child.append(&mut Vec::new());
        assert!(
            child.shares_storage(&base),
            "an empty append must not copy the base"
        );
        child.push(row(512));
        child.append(&mut vec![row(513)]);
        assert!(child.extends(&base));
        assert_eq!(comparisons.load(Ordering::Relaxed), 0);
        let mut grandchild = child.clone();
        grandchild.push(row(514));
        assert!(grandchild.extends(&child));
        assert_eq!(comparisons.load(Ordering::Relaxed), 0);
        // More distant ancestors and independent copies retain value fallback.
        assert!(grandchild.extends(&base));
        let independent = CatalogTable::from(base.to_vec());
        assert!(child.extends(&independent));
        assert!(comparisons.load(Ordering::Relaxed) >= base.len());
        let parent_storage = child.prefix.clone().unwrap();
        child[0].value = usize::MAX;
        assert!(!child.extends(&base));
        assert!(grandchild.extends(&base));
        let mut truncated = grandchild.clone();
        truncated.truncate(1);
        assert!(!truncated.extends(&base));
        let mut reordered = grandchild.clone();
        reordered.swap(0, 1);
        assert!(!reordered.extends(&base));
        // Unique mutable access cannot leave evidence from an earlier clone.
        drop(base);
        assert!(
            parent_storage.upgrade().is_none(),
            "provenance must not retain parent rows"
        );
        drop(child);
        grandchild.clear();
        assert!(!grandchild.extends(&independent));
        let mut parent = CatalogTable::from(vec![row(1)]);
        let mut fork = parent.clone();
        fork.push(row(2));
        assert_eq!(Arc::strong_count(&parent.storage), 1);
        let identity = parent.identity();
        let row_allocation = std::ptr::from_ref(parent.first().unwrap());
        parent[0].value = 3;
        assert_eq!(
            std::ptr::from_ref(parent.first().unwrap()),
            row_allocation,
            "weak proof must not copy uniquely owned rows"
        );
        assert!(!identity.matches(&parent));
        assert!(
            !fork.extends(&parent),
            "a unique parent edit must invalidate its weak identity"
        );
    }
}

#[cfg(test)]
#[path = "catalog_table_tests.rs"]
mod segmented_tests;
