//! Ordered type IDs with inline storage for short lists and unbounded spill.
use std::ops::{Deref, DerefMut};

use smallvec::SmallVec;

/// Type-list storage. Order and duplicates have the same meaning as in a `Vec`;
/// admission and rule operations, rather than storage, enforce set invariants.
#[derive(Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct TypeList<T>(SmallVec<[T; 2]>);

impl<T> Default for TypeList<T> {
    fn default() -> Self {
        Self(SmallVec::new())
    }
}

impl<T: Clone> Clone for TypeList<T> {
    fn clone(&self) -> Self {
        if self.len() <= 2 {
            Self(self.0.clone())
        } else {
            // Vec clones allocate for the occupied length. Preserve that
            // behavior instead of rounding large spilled clones upward.
            Self(SmallVec::from_vec(self.as_slice().to_vec()))
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.0.clone_from(&source.0);
    }
}

impl<T> TypeList<T> {
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        self.0.as_slice()
    }

    /// Transfer spilled storage or collect inline entries into a `Vec`.
    #[must_use]
    pub fn into_vec(self) -> Vec<T> {
        self.0.into_vec()
    }

    /// Retain entries through the same read-only predicate as `Vec::retain`.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.0.retain(|value| keep(value));
    }
}

impl<T> Deref for TypeList<T> {
    type Target = SmallVec<[T; 2]>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> DerefMut for TypeList<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> From<Vec<T>> for TypeList<T> {
    fn from(values: Vec<T>) -> Self {
        if values.len() <= 2 {
            values.into_iter().collect()
        } else {
            Self(SmallVec::from_vec(values))
        }
    }
}

impl<T, const N: usize> From<[T; N]> for TypeList<T> {
    fn from(values: [T; N]) -> Self {
        values.into_iter().collect()
    }
}

impl<T> FromIterator<T> for TypeList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let mut values = SmallVec::with_capacity(iter.size_hint().0);
        values.extend(iter);
        Self(values)
    }
}

impl<T> Extend<T> for TypeList<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        self.0.extend(iter);
    }
}

impl<T> IntoIterator for TypeList<T> {
    type Item = T;
    type IntoIter = smallvec::IntoIter<[T; 2]>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a TypeList<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut TypeList<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for TypeList<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for TypeList<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.as_slice() == other
    }
}

#[cfg(test)]
#[path = "type_list_tests.rs"]
mod tests;
