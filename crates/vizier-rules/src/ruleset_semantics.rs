//! Keep a frozen semantic base intact while collecting a small authoring delta.
use std::collections::BTreeMap;
use std::sync::Arc;

use super::{SemanticDescriptorIr, SemanticNamespace};

#[derive(Debug, Clone)]
pub(super) struct SemanticBuilder<A> {
    base: Arc<[SemanticDescriptorIr<A>]>,
    changes: BTreeMap<SemanticNamespace, BTreeMap<String, SemanticDescriptorIr<A>>>,
}

impl<A> Default for SemanticBuilder<A> {
    fn default() -> Self {
        Self::from_base(Arc::from([]))
    }
}

impl<A: PartialEq> PartialEq for SemanticBuilder<A> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl<A: Eq> Eq for SemanticBuilder<A> {}

impl<A> SemanticBuilder<A> {
    pub(super) fn from_base(base: Arc<[SemanticDescriptorIr<A>]>) -> Self {
        Self {
            base,
            changes: BTreeMap::new(),
        }
    }

    pub(super) fn get(
        &self,
        namespace: SemanticNamespace,
        external_id: &str,
    ) -> Option<&SemanticDescriptorIr<A>> {
        self.changes
            .get(&namespace)
            .and_then(|entries| entries.get(external_id))
            .or_else(|| {
                self.base
                    .binary_search_by(|entry| key(entry).cmp(&(namespace, external_id)))
                    .ok()
                    .map(|index| &self.base[index])
            })
    }

    pub(super) fn insert(&mut self, descriptor: SemanticDescriptorIr<A>) {
        self.changes
            .entry(descriptor.namespace)
            .or_default()
            .insert(descriptor.external_id.clone(), descriptor);
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &SemanticDescriptorIr<A>> {
        let mut base = self.base.iter().peekable();
        let mut changes = self.changes.values().flat_map(BTreeMap::values).peekable();
        std::iter::from_fn(move || match (base.peek(), changes.peek()) {
            (Some(original), Some(replacement)) => match key(original).cmp(&key(replacement)) {
                std::cmp::Ordering::Less => base.next(),
                std::cmp::Ordering::Equal => {
                    base.next();
                    changes.next()
                }
                std::cmp::Ordering::Greater => changes.next(),
            },
            (Some(_), None) => base.next(),
            (None, Some(_)) => changes.next(),
            (None, None) => None,
        })
    }
}

impl<A: Clone> SemanticBuilder<A> {
    pub(super) fn freeze(self) -> Arc<[SemanticDescriptorIr<A>]> {
        if self.changes.is_empty() {
            return self.base;
        }
        let mut merged = Vec::with_capacity(
            self.base.len() + self.changes.values().map(BTreeMap::len).sum::<usize>(),
        );
        let mut base = self.base.iter().peekable();
        for changed in self.changes.into_values().flat_map(BTreeMap::into_values) {
            while base
                .peek()
                .is_some_and(|original| key(original) < key(&changed))
            {
                merged.push(base.next().expect("peeked base entry").clone());
            }
            if base
                .peek()
                .is_some_and(|original| key(original) == key(&changed))
            {
                base.next();
            }
            merged.push(changed);
        }
        merged.extend(base.cloned());
        merged.into()
    }
}

fn key<A>(entry: &SemanticDescriptorIr<A>) -> (SemanticNamespace, &str) {
    (entry.namespace, &entry.external_id)
}

#[cfg(test)]
#[path = "ruleset_semantics_tests.rs"]
mod tests;
