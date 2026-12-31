use std::borrow::Borrow;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, DerefMut, Index, IndexMut};
use std::sync::Arc;

/// Copy-on-write shared value for state subtrees that rarely change across
/// search forks. Cloning increments a reference count, reads dereference in
/// place, and mutable access clones on demand only when shared.
#[derive(Debug, Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }

    #[must_use]
    #[inline]
    pub const fn from_arc(arc: Arc<T>) -> Self {
        Self(arc)
    }

    #[must_use]
    #[inline]
    pub fn to_arc(&self) -> Arc<T> {
        Arc::clone(&self.0)
    }

    #[must_use]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: Clone> Shared<T> {
    #[must_use]
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }

    pub fn make_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> Clone for Shared<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        // Arc can use identity for Eq values. PartialEq also permits
        // values that compare unequal to themselves.
        self.0 == other.0
    }
}

impl<T: Eq> Eq for Shared<T> {}

impl<T: PartialEq> PartialEq<[T]> for Shared<Vec<T>> {
    #[inline]
    fn eq(&self, other: &[T]) -> bool {
        self.0.as_slice() == other
    }
}

impl<T: PartialEq> PartialEq<&[T]> for Shared<Vec<T>> {
    #[inline]
    fn eq(&self, other: &&[T]) -> bool {
        self.0.as_slice() == *other
    }
}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for Shared<Vec<T>> {
    #[inline]
    fn eq(&self, other: &[T; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}

impl<T: PartialEq> PartialEq<Vec<T>> for Shared<Vec<T>> {
    #[inline]
    fn eq(&self, other: &Vec<T>) -> bool {
        *self.0 == *other
    }
}

impl<T: PartialOrd> PartialOrd for Shared<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(&other.0)
    }
}

impl<T: Ord> Ord for Shared<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if Arc::ptr_eq(&self.0, &other.0) {
            return std::cmp::Ordering::Equal;
        }
        (*self.0).cmp(&*other.0)
    }
}

impl<T: Hash> Hash for Shared<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (*self.0).hash(state);
    }
}

impl<T> From<T> for Shared<T> {
    #[inline]
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<A, const N: usize> From<[A; N]> for Shared<std::collections::VecDeque<A>> {
    #[inline]
    fn from(value: [A; N]) -> Self {
        Self::new(std::collections::VecDeque::from(value))
    }
}

impl<A, T: FromIterator<A>> FromIterator<A> for Shared<T> {
    #[inline]
    fn from_iter<I: IntoIterator<Item = A>>(iter: I) -> Self {
        Self::new(T::from_iter(iter))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> AsRef<T> for Shared<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T> Borrow<T> for Shared<T> {
    #[inline]
    fn borrow(&self) -> &T {
        &self.0
    }
}

impl<T: Index<Idx>, Idx> Index<Idx> for Shared<T> {
    type Output = T::Output;

    #[inline]
    fn index(&self, index: Idx) -> &Self::Output {
        self.0.index(index)
    }
}

impl<T: Clone + IndexMut<Idx>, Idx> IndexMut<Idx> for Shared<T> {
    #[inline]
    fn index_mut(&mut self, index: Idx) -> &mut Self::Output {
        Arc::make_mut(&mut self.0).index_mut(index)
    }
}

#[expect(
    clippy::into_iter_without_iter,
    reason = "Shared<T> exposes iter through Deref<Target = T>"
)]
impl<'a, T> IntoIterator for &'a Shared<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        (&*self.0).into_iter()
    }
}

#[expect(
    clippy::into_iter_without_iter,
    reason = "Shared<T> exposes iter_mut through DerefMut<Target = T>"
)]
impl<'a, T: Clone> IntoIterator for &'a mut Shared<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        Arc::make_mut(&mut self.0).into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::Shared;

    #[test]
    fn writing_a_fork_detaches_only_the_mutated_value() {
        let original = Shared::new(vec![2, 3]);
        let sibling = original.clone();
        let mut fork = original.clone();
        assert!(original.ptr_eq(&fork));
        assert_eq!(fork[1], 3);
        assert!(original.ptr_eq(&fork));

        fork[1] = 5;
        assert!(!original.ptr_eq(&fork));
        assert!(original.ptr_eq(&sibling));
        assert_eq!(sibling, [2, 3]);
        assert_eq!(original, [2, 3]);
        assert_eq!(fork.into_inner(), [2, 5]);
    }

    #[test]
    fn sharing_preserves_partial_comparisons() {
        let value = Shared::new(f32::NAN);
        let other = value.clone();
        assert!(value.ptr_eq(&other));
        assert_ne!(value, other);
        assert_eq!(value.partial_cmp(&other), None);
    }
}
