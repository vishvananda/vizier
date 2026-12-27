use crate::{CardNameId, DefinitionCatalog};
use std::collections::BTreeMap;
use std::sync::Arc;
use vizier_core::Hash256;
use vizier_rules::SemanticNamespace;

/// Resolves a stable name identity through the catalog's immutable typed index.
#[must_use]
pub fn card_name_by_semantic_hash(
    catalog: &DefinitionCatalog,
    hash: Hash256,
) -> Option<(CardNameId, &str)> {
    let id = catalog.by_card_name_hash.get(&hash).copied().flatten()?;
    Some((
        id,
        catalog.registries.card_names.get(id)?.external_id.as_str(),
    ))
}

/// The stable identity of a card name of this catalog, which a predicate
/// states.
#[must_use]
pub fn card_name_semantic_hash(catalog: &DefinitionCatalog, id: CardNameId) -> Option<Hash256> {
    let name = &catalog.registries.card_names.get(id)?.external_id;
    Some(crate::semantic_descriptor_hash(
        SemanticNamespace::CardName,
        name,
    ))
}

/// Reassembles the portable little-endian operands of a card name reference.
#[must_use]
pub fn card_name_hash_from_words(words: [i64; vizier_rules::CARD_NAME_HASH_WORDS]) -> Hash256 {
    let mut hash = [0; 32];
    for (chunk, word) in hash.as_chunks_mut::<8>().0.iter_mut().zip(words) {
        *chunk = word.to_le_bytes();
    }
    Hash256(hash)
}

pub(crate) fn index(
    registry: &crate::SemanticRegistry<crate::model::CardNameKey>,
) -> Arc<BTreeMap<Hash256, Option<CardNameId>>> {
    Arc::clone(
        registry
            .storage
            .names
            .get_or_init(|| Arc::new(build_index(registry))),
    )
}

fn build_index(
    registry: &crate::SemanticRegistry<crate::model::CardNameKey>,
) -> BTreeMap<Hash256, Option<CardNameId>> {
    let mut names = BTreeMap::new();
    for (index, entry) in registry.entries().iter().enumerate() {
        let id = CardNameId::from_index(u32::try_from(index).expect("validated registry capacity"));
        insert_name(&mut names, id, &entry.external_id);
    }
    names
}

/// Extend the already constructed immutable name index with one new dense ID.
/// This path is called only by the registry's append-only mutation boundary.
pub(crate) fn insert_name<K>(
    names: &mut crate::registry_storage::NameIndex<K>,
    id: vizier_core::DenseId<K>,
    external_id: &str,
) {
    #[cfg(test)]
    HASHED_NAMES.with(|count| count.set(count.get() + 1));
    let hash = crate::semantic_descriptor_hash(SemanticNamespace::CardName, external_id);
    names
        .entry(hash)
        .and_modify(|entry| *entry = None)
        .or_insert(Some(id));
}
#[cfg(test)]
thread_local! { static HASHED_NAMES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SemanticRegistry,
        model::{CardNameKey, RegistryEntry},
    };

    fn registry(names: &[&str]) -> SemanticRegistry<CardNameKey> {
        SemanticRegistry {
            storage: Arc::new(crate::registry_storage::RegistryStorage::new(
                names
                    .iter()
                    .map(|name| RegistryEntry {
                        external_id: (*name).into(),
                        schema_version: 1,
                    })
                    .collect(),
                names
                    .iter()
                    .enumerate()
                    .map(|(index, name)| {
                        (
                            (*name).into(),
                            CardNameId::from_index(u32::try_from(index).unwrap()),
                        )
                    })
                    .collect(),
            )),
            marker: std::marker::PhantomData,
        }
    }

    #[test]
    fn registry_lookup_shares_only_unchanged_names() {
        let original = registry(&["Forest"]);
        let independently_built = registry(&["Forest"]);
        let first = index(&original);
        assert_eq!(original, independently_built, "cache is not semantic state");
        let mut edited = original.clone();
        assert!(Arc::ptr_eq(&first, &index(&edited)));
        HASHED_NAMES.with(|count| count.set(0));
        edited
            .extend_preserving_ids(&registry(&["Forest", "Island"]))
            .unwrap();
        let second = index(&edited);
        assert_eq!(
            HASHED_NAMES.with(std::cell::Cell::get),
            1,
            "hash only the appended name"
        );
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(*second, build_index(&edited));
        assert_eq!(*first, build_index(&original));
        // The unique-storage path must invalidate an already populated lookup too.
        edited
            .extend_preserving_ids(&registry(&["Mountain"]))
            .unwrap();
        assert_ne!(*second, *index(&edited));
        assert_eq!(*index(&edited), build_index(&edited));
        assert_eq!(edited.id_for("Forest"), Some(CardNameId::from_index(0)));
        assert_eq!(edited.id_for("Island"), Some(CardNameId::from_index(1)));
        assert_eq!(edited.id_for("Mountain"), Some(CardNameId::from_index(2)));
        let mut partial = original.clone();
        let mut conflicting = registry(&["Island", "Forest"]);
        Arc::make_mut(&mut conflicting.storage).entries[1].schema_version = 2;
        HASHED_NAMES.with(|count| count.set(0));
        assert!(partial.extend_preserving_ids(&conflicting).is_err());
        assert_eq!(HASHED_NAMES.with(std::cell::Cell::get), 1);
        assert_eq!(
            *index(&partial),
            build_index(&partial),
            "a partial append before refusal still has exact indexes"
        );
        assert_eq!(*index(&original), *first);
    }
}
