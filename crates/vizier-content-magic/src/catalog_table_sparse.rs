//! Compact resident rows keyed by their unchanged release-wide indices.
use super::{Arc, CatalogTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogTableError {
    NonCanonicalIndices,
    MissingIndex(usize),
    IndexCapacity,
}
impl std::fmt::Display for CatalogTableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid catalog table: {self:?}")
    }
}
impl std::error::Error for CatalogTableError {}

/// Exact, ordered definition indices, independent of physical row positions.
pub enum Indices<'a> {
    Dense(std::ops::Range<usize>),
    Sparse(std::iter::Copied<std::slice::Iter<'a, usize>>),
}
impl Iterator for Indices<'_> {
    type Item = usize;
    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dense(range) => range.next(),
            Self::Sparse(indices) => indices.next(),
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Dense(range) => range.size_hint(),
            Self::Sparse(indices) => indices.size_hint(),
        }
    }
}
impl DoubleEndedIterator for Indices<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dense(range) => range.next_back(),
            Self::Sparse(indices) => indices.next_back(),
        }
    }
}
impl ExactSizeIterator for Indices<'_> {}
impl std::iter::FusedIterator for Indices<'_> {}

impl<T> CatalogTable<T> {
    /// Constructs resident rows in strictly increasing definition-index order.
    /// No allocation is sized by the highest ID. The caller owns input bounds
    /// and catalog/reference admission; this checks storage shape only.
    /// # Errors
    /// Refuses duplicate, descending or unrepresentable indices.
    pub fn from_indexed(rows: Vec<(usize, T)>) -> Result<Self, CatalogTableError> {
        if rows.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(CatalogTableError::NonCanonicalIndices);
        }
        if rows.last().is_some_and(|(index, _)| *index == usize::MAX) {
            return Err(CatalogTableError::IndexCapacity);
        }
        let dense = rows.iter().enumerate().all(|(i, row)| i == row.0);
        let (indices, values): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        Ok(Self::from_rows(values, (!dense).then(|| Arc::new(indices))))
    }

    #[must_use]
    pub fn is_dense(&self) -> bool {
        self.storage.indices.is_none()
    }

    /// Upper bound for indices. Use `get` to check membership within this bound.
    #[must_use]
    pub fn index_extent(&self) -> usize {
        self.storage.indices.as_ref().map_or(self.len(), |indices| {
            indices.last().copied().map_or(0, |index| index + 1)
        })
    }

    #[must_use]
    pub fn indices(&self) -> Indices<'_> {
        match &self.storage.indices {
            None => Indices::Dense(0..self.len()),
            Some(indices) => Indices::Sparse(indices.iter().copied()),
        }
    }

    #[must_use]
    pub fn indexed(&self) -> impl ExactSizeIterator<Item = (usize, &T)> + DoubleEndedIterator + '_ {
        self.indices().zip(self.iter())
    }

    pub(super) fn position(&self, index: usize) -> Option<usize> {
        match &self.storage.indices {
            None => (index < self.len()).then_some(index),
            Some(indices) => indices.binary_search(&index).ok(),
        }
    }

    /// Maps only resident rows, keeping the same index namespace.
    #[must_use]
    pub fn map<U>(&self, mut map: impl FnMut(&T) -> U) -> CatalogTable<U> {
        CatalogTable::from_rows(
            self.iter().map(&mut map).collect::<Vec<_>>(),
            self.storage.indices.clone(),
        )
    }
}

impl<T: Clone> CatalogTable<T> {
    /// Copies only selected resident rows, without retaining the source table.
    /// # Errors
    /// Refuses noncanonical selections or an index absent from the source.
    pub fn select(&self, indices: &[usize]) -> Result<Self, CatalogTableError> {
        if indices.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(CatalogTableError::NonCanonicalIndices);
        }
        let rows = indices
            .iter()
            .map(|&index| {
                self.get(index)
                    .cloned()
                    .map(|row| (index, row))
                    .ok_or(CatalogTableError::MissingIndex(index))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_indexed(rows)
    }
}

#[cfg(test)]
#[path = "catalog_table_sparse_tests.rs"]
mod tests;
