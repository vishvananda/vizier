//! Checked definition indexing for game-owned catalog assembly and admission.
use std::collections::{BTreeMap, btree_map::Entry};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionIndexError {
    Capacity,
    NonCanonicalId,
    DuplicateKey,
}
/// Builds a cold source-key lookup in canonical definition order.
/// Games retain their ID types, ordering policy and key vocabulary. No sorting
/// or ID reassignment happens here, so linked typed references cannot drift.
#[derive(Debug, Clone)]
pub struct DefinitionIndexBuilder<I> {
    by_key: BTreeMap<String, I>,
    limit: usize,
    index: fn(I) -> Option<usize>,
    order: IndexOrder,
}
#[derive(Debug, Clone, Copy)]
enum IndexOrder {
    Dense,
    Increasing(Option<usize>),
}
impl<I: Copy> DefinitionIndexBuilder<I> {
    #[must_use]
    pub fn new(limit: usize, index: fn(I) -> Option<usize>) -> Self {
        Self {
            by_key: BTreeMap::new(),
            limit,
            index,
            order: IndexOrder::Dense,
        }
    }
    /// Index resident definitions in strictly increasing release-wide ID order.
    #[must_use]
    pub fn new_sparse(limit: usize, index: fn(I) -> Option<usize>) -> Self {
        Self {
            order: IndexOrder::Increasing(None),
            ..Self::new(limit, index)
        }
    }
    /// Add one definition after any game-owned key/record validation.
    /// A refused definition never replaces an existing key or consumes an ID.
    /// # Errors
    /// Refuses capacity overflow, noncanonical IDs and duplicate source keys.
    pub fn insert(&mut self, key: &str, id: I) -> Result<(), DefinitionIndexError> {
        if self.by_key.len() >= self.limit {
            return Err(DefinitionIndexError::Capacity);
        }
        let index = (self.index)(id).ok_or(DefinitionIndexError::Capacity)?;
        let valid = match self.order {
            IndexOrder::Dense => index == self.by_key.len(),
            IndexOrder::Increasing(last) => last.is_none_or(|previous| previous < index),
        };
        if !valid {
            return Err(DefinitionIndexError::NonCanonicalId);
        }
        match self.by_key.entry(key.to_owned()) {
            Entry::Vacant(entry) => {
                entry.insert(id);
                if let IndexOrder::Increasing(last) = &mut self.order {
                    *last = Some(index);
                }
                Ok(())
            }
            Entry::Occupied(_) => Err(DefinitionIndexError::DuplicateKey),
        }
    }
    #[must_use]
    pub fn finish(self) -> BTreeMap<String, I> {
        self.by_key
    }
}
