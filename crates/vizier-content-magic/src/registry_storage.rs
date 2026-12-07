//! Immutable registry storage and its derived card-name lookup.
use crate::model::RegistryEntry;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use vizier_core::{DenseId, Hash256};

pub(crate) type NameIndex<K> = BTreeMap<Hash256, Option<DenseId<K>>>;

#[derive(Debug)]
pub(crate) struct RegistryStorage<K> {
    pub(crate) entries: Vec<RegistryEntry>,
    pub(crate) by_external_id: BTreeMap<String, DenseId<K>>,
    pub(crate) names: OnceLock<Arc<NameIndex<K>>>,
}

impl<K> RegistryStorage<K> {
    pub(crate) fn new(
        entries: Vec<RegistryEntry>,
        by_external_id: BTreeMap<String, DenseId<K>>,
    ) -> Self {
        Self {
            entries,
            by_external_id,
            names: OnceLock::new(),
        }
    }
}

impl<K> Clone for RegistryStorage<K> {
    fn clone(&self) -> Self {
        Self::new(self.entries.clone(), self.by_external_id.clone())
    }
}

impl<K: PartialEq> PartialEq for RegistryStorage<K> {
    fn eq(&self, other: &Self) -> bool {
        // Cache population cannot change semantic registry equality.
        self.entries == other.entries && self.by_external_id == other.by_external_id
    }
}
impl<K: Eq> Eq for RegistryStorage<K> {}
