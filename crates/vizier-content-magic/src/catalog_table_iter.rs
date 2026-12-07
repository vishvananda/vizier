//! Exact-length iteration over shared contiguous catalog segments.
use super::Chunk;

type Rows<'a, T> = std::iter::FlatMap<
    std::slice::Iter<'a, Chunk<T>>,
    std::slice::Iter<'a, T>,
    fn(&'a Chunk<T>) -> std::slice::Iter<'a, T>,
>;

pub struct Iter<'a, T> {
    rows: Rows<'a, T>,
    remaining: usize,
}
impl<'a, T> Iter<'a, T> {
    pub(super) fn new(chunks: &'a [Chunk<T>], remaining: usize) -> Self {
        Self {
            rows: chunks.iter().flat_map(|chunk| chunk.rows.iter()),
            remaining,
        }
    }
}
impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<Self::Item> {
        let next = self.rows.next();
        self.remaining -= usize::from(next.is_some());
        next
    }
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let next = self.rows.nth(n);
        self.remaining = self.remaining.saturating_sub(n.saturating_add(1));
        next
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}
impl<T> DoubleEndedIterator for Iter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let next = self.rows.next_back();
        self.remaining -= usize::from(next.is_some());
        next
    }
    fn nth_back(&mut self, n: usize) -> Option<Self::Item> {
        let next = self.rows.nth_back(n);
        self.remaining = self.remaining.saturating_sub(n.saturating_add(1));
        next
    }
}
impl<T> ExactSizeIterator for Iter<'_, T> {}
impl<T> std::iter::FusedIterator for Iter<'_, T> {}
