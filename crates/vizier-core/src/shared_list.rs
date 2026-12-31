use std::borrow::Borrow;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

use crate::ObjectId;

/// Copy-on-write prefix-sliced sequence of [`ObjectId`]s for zone membership.
///
/// Empty lists hold `None` (zero heap allocation and zero atomic reference
/// count operations on clone/drop). Popping from the end (library draw, stack
/// resolution) decrements `len` in O(1) without cloning the underlying `Vec`.
#[derive(Debug, Default)]
pub struct SharedObjectList {
    data: Option<Arc<Vec<ObjectId>>>,
    len: usize,
}

impl SharedObjectList {
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self { data: None, len: 0 }
    }

    #[must_use]
    #[inline]
    pub fn as_slice(&self) -> &[ObjectId] {
        match &self.data {
            Some(arc) => &arc.as_slice()[..self.len],
            None => &[],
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

    #[inline]
    pub fn clear(&mut self) {
        self.data = None;
        self.len = 0;
    }

    #[inline]
    pub fn truncate(&mut self, new_len: usize) {
        if new_len < self.len {
            self.len = new_len;
            if self.len == 0 {
                self.data = None;
            }
        }
    }

    /// Removes and returns the last object in O(1) without cloning a shared buffer.
    #[inline]
    pub fn pop(&mut self) -> Option<ObjectId> {
        if self.len == 0 {
            return None;
        }
        let id = self.as_slice()[self.len - 1];
        self.len -= 1;
        if self.len == 0 {
            self.data = None;
        }
        Some(id)
    }

    /// Returns a unique mutable `Vec` trimmed to `self.len`.
    #[inline]
    fn unique_vec(&mut self, extra_capacity: usize) -> &mut Vec<ObjectId> {
        let len = self.len;
        let needs_clone = match &self.data {
            None => false,
            Some(arc) => Arc::strong_count(arc) > 1,
        };
        if needs_clone {
            let src = &self.data.as_ref().expect("present").as_slice()[..len];
            let mut copy = Vec::with_capacity(len.saturating_add(extra_capacity));
            copy.extend_from_slice(src);
            self.data = Some(Arc::new(copy));
        }
        let arc = self
            .data
            .get_or_insert_with(|| Arc::new(Vec::with_capacity(extra_capacity)));
        let vec = Arc::make_mut(arc);
        if vec.len() != len {
            vec.truncate(len);
        }
        vec
    }

    #[inline]
    pub fn push(&mut self, id: ObjectId) {
        let vec = self.unique_vec(1);
        vec.push(id);
        self.len = vec.len();
    }

    #[inline]
    pub fn insert(&mut self, index: usize, id: ObjectId) {
        if index == self.len {
            self.push(id);
            return;
        }
        let vec = self.unique_vec(1);
        vec.insert(index, id);
        self.len = vec.len();
    }

    /// Removes and returns the element at `index`, shifting subsequent elements
    /// left.
    ///
    /// # Panics
    /// Panics if `index >= self.len()`.
    #[inline]
    pub fn remove(&mut self, index: usize) -> ObjectId {
        assert!(
            index < self.len,
            "SharedObjectList::remove index out of bounds"
        );
        if index + 1 == self.len {
            return self.pop().expect("non-empty list");
        }
        let vec = self.unique_vec(0);
        let removed = vec.remove(index);
        self.len = vec.len();
        if self.len == 0 {
            self.data = None;
        }
        removed
    }

    /// Removes `id` from the list, checking the tail first so library draws and
    /// stack pops complete in O(1) without scanning or cloning.
    #[inline]
    pub fn remove_id(&mut self, id: ObjectId) -> bool {
        let slice = self.as_slice();
        if slice.last() == Some(&id) {
            self.len -= 1;
            if self.len == 0 {
                self.data = None;
            }
            return true;
        }
        if let Some(index) = slice.iter().position(|candidate| *candidate == id) {
            self.remove(index);
            return true;
        }
        false
    }

    #[inline]
    pub fn retain(&mut self, mut predicate: impl FnMut(&ObjectId) -> bool) {
        if self.len == 0 {
            return;
        }
        let vec = self.unique_vec(0);
        vec.retain(|id| predicate(id));
        self.len = vec.len();
        if self.len == 0 {
            self.data = None;
        }
    }

    #[inline]
    pub fn replace_from_slice(&mut self, slice: &[ObjectId]) {
        if slice.is_empty() {
            self.clear();
            return;
        }
        if let Some(arc) = self.data.as_mut()
            && let Some(vec) = Arc::get_mut(arc)
        {
            vec.clear();
            vec.extend_from_slice(slice);
            self.len = vec.len();
            return;
        }
        self.len = slice.len();
        self.data = Some(Arc::new(slice.to_vec()));
    }

    #[inline]
    pub fn extend_from_slice(&mut self, slice: &[ObjectId]) {
        if slice.is_empty() {
            return;
        }
        let vec = self.unique_vec(slice.len());
        vec.extend_from_slice(slice);
        self.len = vec.len();
    }

    /// Swaps the elements at indices `a` and `b`.
    ///
    /// # Panics
    /// Panics if `a >= self.len()` or `b >= self.len()`.
    #[inline]
    pub fn swap(&mut self, a: usize, b: usize) {
        assert!(
            a < self.len && b < self.len,
            "SharedObjectList::swap index out of bounds"
        );
        if a == b {
            return;
        }
        let vec = self.unique_vec(0);
        vec.swap(a, b);
    }

    #[inline]
    pub fn reverse(&mut self) {
        if self.len <= 1 {
            return;
        }
        let vec = self.unique_vec(0);
        vec.reverse();
    }

    #[inline]
    pub fn splice<R, I>(&mut self, range: R, replace_with: I)
    where
        R: std::ops::RangeBounds<usize>,
        I: IntoIterator<Item = ObjectId>,
    {
        let mut iter = replace_with.into_iter();
        let (lower, _) = iter.size_hint();
        if self.len == 0 && lower == 0 {
            let Some(first) = iter.next() else {
                return;
            };
            let vec = self.unique_vec(1);
            vec.push(first);
            vec.extend(iter);
            self.len = vec.len();
            return;
        }
        let vec = self.unique_vec(lower);
        vec.splice(range, iter);
        self.len = vec.len();
        if self.len == 0 {
            self.data = None;
        }
    }

    #[must_use]
    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        self.len == other.len
            && match (&self.data, &other.data) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
}

impl Clone for SharedObjectList {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            data: self.data.clone(),
            len: self.len,
        }
    }
}

impl Deref for SharedObjectList {
    type Target = [ObjectId];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl AsRef<[ObjectId]> for SharedObjectList {
    #[inline]
    fn as_ref(&self) -> &[ObjectId] {
        self.as_slice()
    }
}

impl Borrow<[ObjectId]> for SharedObjectList {
    #[inline]
    fn borrow(&self) -> &[ObjectId] {
        self.as_slice()
    }
}

impl PartialEq for SharedObjectList {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        if self.len == 0 {
            return true;
        }
        if let (Some(a), Some(b)) = (&self.data, &other.data)
            && Arc::ptr_eq(a, b)
        {
            return true;
        }
        self.as_slice() == other.as_slice()
    }
}

impl Eq for SharedObjectList {}

impl PartialEq<[ObjectId]> for SharedObjectList {
    #[inline]
    fn eq(&self, other: &[ObjectId]) -> bool {
        self.as_slice() == other
    }
}

impl PartialEq<&[ObjectId]> for SharedObjectList {
    #[inline]
    fn eq(&self, other: &&[ObjectId]) -> bool {
        self.as_slice() == *other
    }
}

impl<const N: usize> PartialEq<[ObjectId; N]> for SharedObjectList {
    #[inline]
    fn eq(&self, other: &[ObjectId; N]) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<Vec<ObjectId>> for SharedObjectList {
    #[inline]
    fn eq(&self, other: &Vec<ObjectId>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialOrd for SharedObjectList {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SharedObjectList {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if self.ptr_eq(other) {
            return std::cmp::Ordering::Equal;
        }
        self.as_slice().cmp(other.as_slice())
    }
}

impl Hash for SharedObjectList {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl From<Vec<ObjectId>> for SharedObjectList {
    #[inline]
    fn from(value: Vec<ObjectId>) -> Self {
        let len = value.len();
        if len == 0 {
            Self::new()
        } else {
            Self {
                data: Some(Arc::new(value)),
                len,
            }
        }
    }
}

impl From<&[ObjectId]> for SharedObjectList {
    #[inline]
    fn from(value: &[ObjectId]) -> Self {
        if value.is_empty() {
            Self::new()
        } else {
            Self {
                data: Some(Arc::new(value.to_vec())),
                len: value.len(),
            }
        }
    }
}

impl FromIterator<ObjectId> for SharedObjectList {
    #[inline]
    fn from_iter<I: IntoIterator<Item = ObjectId>>(iter: I) -> Self {
        Self::from(iter.into_iter().collect::<Vec<_>>())
    }
}

impl Extend<ObjectId> for SharedObjectList {
    #[inline]
    fn extend<I: IntoIterator<Item = ObjectId>>(&mut self, iter: I) {
        let mut iter = iter.into_iter();
        if let Some(first) = iter.next() {
            let (lower, _) = iter.size_hint();
            let vec = self.unique_vec(lower.saturating_add(1));
            vec.push(first);
            vec.extend(iter);
            self.len = vec.len();
        }
    }
}

impl<'a> IntoIterator for &'a SharedObjectList {
    type Item = &'a ObjectId;
    type IntoIter = std::slice::Iter<'a, ObjectId>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(slot: u32) -> ObjectId {
        ObjectId::from_parts(slot, 1)
    }

    #[test]
    fn prefix_pop_preserves_parent_without_cloning() {
        let parent = SharedObjectList::from(vec![id(0), id(1), id(2), id(3)]);
        let mut child = parent.clone();
        assert_eq!(child.pop(), Some(id(3)));
        assert_eq!(child.as_slice(), &[id(0), id(1), id(2)]);
        assert_eq!(parent.as_slice(), &[id(0), id(1), id(2), id(3)]);
        assert!(Arc::ptr_eq(
            parent.data.as_ref().unwrap(),
            child.data.as_ref().unwrap()
        ));
        child.push(id(9));
        assert_eq!(child.as_slice(), &[id(0), id(1), id(2), id(9)]);
        assert_eq!(parent.as_slice(), &[id(0), id(1), id(2), id(3)]);
    }

    #[test]
    fn remove_id_tail_pop_is_zero_clone_and_empty_drops_arc() {
        let parent = SharedObjectList::from(vec![id(10), id(20)]);
        let mut child = parent.clone();
        assert!(child.remove_id(id(20)));
        assert!(Arc::ptr_eq(
            parent.data.as_ref().unwrap(),
            child.data.as_ref().unwrap()
        ));
        assert!(child.remove_id(id(10)));
        assert!(child.is_empty());
        assert!(child.data.is_none());
        assert_eq!(parent.as_slice(), &[id(10), id(20)]);
    }

    #[test]
    fn swap_reverse_and_splice_preserve_parent() {
        let parent = SharedObjectList::from(vec![id(1), id(2), id(3)]);
        let mut child = parent.clone();
        child.swap(0, 2);
        assert_eq!(child.as_slice(), &[id(3), id(2), id(1)]);
        child.reverse();
        assert_eq!(child.as_slice(), &[id(1), id(2), id(3)]);
        child.splice(0..0, [id(9), id(8)]);
        assert_eq!(child.as_slice(), &[id(9), id(8), id(1), id(2), id(3)]);
        assert_eq!(parent.as_slice(), &[id(1), id(2), id(3)]);
    }
}
