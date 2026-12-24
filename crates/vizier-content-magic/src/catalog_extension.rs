//! Cold catalog extension checks shared by authoring and native migration.
use crate::{CatalogError, DefinitionCatalog, SemanticRegistries, SemanticRegistry};
use vizier_core::DenseId;

impl<K> SemanticRegistry<K> {
    /// A registry that holds each name at its position, as a ledger states it.
    /// # Errors
    /// Refuses a repeated name or exhausted IDs.
    #[doc(hidden)]
    pub fn from_ordered_names(names: &[String]) -> Result<Self, CatalogError> {
        let mut entries = Vec::with_capacity(names.len());
        let mut by_external_id = std::collections::BTreeMap::new();
        for (index, name) in names.iter().enumerate() {
            let index = u32::try_from(index).map_err(|_| CatalogError::Capacity)?;
            if by_external_id
                .insert(name.clone(), DenseId::from_index(index))
                .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
            entries.push(crate::model::RegistryEntry {
                external_id: name.clone(),
                schema_version: 1,
            });
        }
        Ok(Self {
            storage: std::sync::Arc::new(crate::registry_storage::RegistryStorage::new(
                entries,
                by_external_id,
            )),
            marker: std::marker::PhantomData,
        })
    }

    /// Build the ruleset vocabulary while preserving an optional parent's IDs.
    /// Unchanged entries retain their immutable storage and derived lookups.
    /// # Errors
    /// Refuses missing required names, conflicting schemas or exhausted IDs.
    #[doc(hidden)]
    pub fn from_ruleset_extending(
        ruleset: &vizier_rules::Ruleset,
        namespace: vizier_rules::SemanticNamespace,
        required: &std::collections::BTreeSet<String>,
        parent: Option<&Self>,
    ) -> Result<Self, CatalogError> {
        let Some(parent) = parent else {
            return Self::from_ruleset(ruleset, namespace, required);
        };
        if required
            .iter()
            .any(|name| ruleset.semantic(namespace, name).is_none())
        {
            return Err(CatalogError::MissingSemantic);
        }
        let mut result = Self {
            storage: std::sync::Arc::clone(&parent.storage),
            marker: std::marker::PhantomData,
        };
        for descriptor in ruleset
            .semantics()
            .iter()
            .filter(|entry| entry.namespace == namespace)
        {
            if let Some(id) = result.id_for(&descriptor.external_id) {
                if result.get(id).is_none_or(|entry| {
                    entry.schema_version != 1 || entry.external_id != descriptor.external_id
                }) {
                    return Err(CatalogError::InvalidReference);
                }
            } else {
                result.append_entry(crate::model::RegistryEntry {
                    external_id: descriptor.external_id.clone(),
                    schema_version: 1,
                })?;
            }
        }
        Ok(result)
    }

    /// Append missing semantic entries without renumbering existing entries.
    ///
    /// # Errors
    /// Refuses a changed schema or exhausted dense ID space.
    pub fn extend_preserving_ids(&mut self, additions: &Self) -> Result<(), CatalogError> {
        for entry in additions.entries() {
            if let Some(id) = self.id_for(&entry.external_id) {
                if self.get(id) != Some(entry) {
                    return Err(CatalogError::InvalidReference);
                }
            } else {
                self.append_entry(entry.clone())?;
            }
        }
        Ok(())
    }

    fn append_entry(&mut self, entry: crate::model::RegistryEntry) -> Result<(), CatalogError> {
        let index = u32::try_from(self.entries().len()).map_err(|_| CatalogError::Capacity)?;
        let id = DenseId::from_index(index);
        // Generic storage cloning still discards derived lookups for arbitrary
        // internal edits. Only this append boundary carries the exact old map.
        let inherited = self.storage.names.get().cloned();
        let storage = std::sync::Arc::make_mut(&mut self.storage);
        let mut names = storage.names.take().or(inherited);
        if let Some(names) = &mut names {
            crate::card_name_hash::insert_name(
                std::sync::Arc::make_mut(names),
                id,
                &entry.external_id,
            );
        }
        storage.by_external_id.insert(entry.external_id.clone(), id);
        storage.entries.push(entry);
        if let Some(names) = names {
            storage.names = std::sync::OnceLock::from(names);
        }
        Ok(())
    }
}

impl SemanticRegistries {
    /// # Errors
    /// Refuses incompatible semantic entry schemas or capacity overflow.
    pub fn extend_preserving_ids(&mut self, additions: &Self) -> Result<(), CatalogError> {
        let mut candidate = self.clone();
        candidate
            .supertypes
            .extend_preserving_ids(&additions.supertypes)?;
        candidate
            .card_types
            .extend_preserving_ids(&additions.card_types)?;
        candidate
            .subtypes
            .extend_preserving_ids(&additions.subtypes)?;
        candidate
            .keywords
            .extend_preserving_ids(&additions.keywords)?;
        candidate
            .mechanics
            .extend_preserving_ids(&additions.mechanics)?;
        candidate
            .card_names
            .extend_preserving_ids(&additions.card_names)?;
        *self = candidate;
        Ok(())
    }
}

impl DefinitionCatalog {
    /// Every old ID retains its exact typed meaning, including program bodies.
    #[must_use]
    pub fn extends_without_relinking(&self, parent: &Self) -> bool {
        self.cards.extends(&parent.cards)
            && self.faces.extends(&parent.faces)
            && self.abilities.extends(&parent.abilities)
            && self.tokens.extends(&parent.tokens)
            && self.costs.extends(&parent.costs)
            && self.programs.extends(&parent.programs)
            && self.components.extends(&parent.components)
            && self.printings.extends(&parent.printings)
            && self
                .registries
                .supertypes
                .entries()
                .starts_with(parent.registries.supertypes.entries())
            && self
                .registries
                .card_types
                .entries()
                .starts_with(parent.registries.card_types.entries())
            && self
                .registries
                .subtypes
                .entries()
                .starts_with(parent.registries.subtypes.entries())
            && self
                .registries
                .keywords
                .entries()
                .starts_with(parent.registries.keywords.entries())
            && self
                .registries
                .mechanics
                .entries()
                .starts_with(parent.registries.mechanics.entries())
            && self
                .registries
                .card_names
                .entries()
                .starts_with(parent.registries.card_names.entries())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{RulesetBuilder, SemanticDescriptor, SemanticNamespace};

    #[test]
    fn direct_registry_extension_matches_full_rebuild_and_preserves_ids() {
        let namespace = SemanticNamespace::CardName;
        let ruleset = |names: &[&str]| {
            let mut builder = RulesetBuilder::default();
            for name in names {
                builder
                    .register_semantic(SemanticDescriptor {
                        namespace,
                        external_id: (*name).into(),
                        schema_version: 1,
                        content_hash: crate::semantic_descriptor_hash(namespace, name),
                        required_capabilities: BTreeSet::new(),
                    })
                    .unwrap();
            }
            builder.freeze().unwrap()
        };
        let base = ruleset(&["Zebra"]);
        let parent: SemanticRegistry<crate::model::CardNameKey> =
            SemanticRegistry::from_ruleset(&base, namespace, &BTreeSet::new()).unwrap();
        let extended = ruleset(&["Ant", "Zebra"]);
        let additions =
            SemanticRegistry::from_ruleset(&extended, namespace, &BTreeSet::new()).unwrap();
        let original_names = crate::card_name_hash::index(&parent);
        let mut reference = parent.clone();
        reference.extend_preserving_ids(&additions).unwrap();
        let actual = SemanticRegistry::from_ruleset_extending(
            &extended,
            namespace,
            &BTreeSet::new(),
            Some(&parent),
        )
        .unwrap();
        assert_eq!(actual, reference);
        assert_eq!(
            crate::card_name_hash::index(&actual),
            crate::card_name_hash::index(&reference)
        );
        assert_eq!(crate::card_name_hash::index(&parent), original_names);
        assert_eq!(actual.id_for("Zebra"), parent.id_for("Zebra"));
        assert_eq!(actual.id_for("Ant"), Some(DenseId::from_index(1)));
        let unchanged = SemanticRegistry::from_ruleset_extending(
            &extended,
            namespace,
            &BTreeSet::new(),
            Some(&actual),
        )
        .unwrap();
        assert!(std::sync::Arc::ptr_eq(&unchanged.storage, &actual.storage));
        assert_eq!(
            SemanticRegistry::from_ruleset_extending(
                &extended,
                namespace,
                &BTreeSet::from(["Missing".to_owned()]),
                Some(&parent)
            ),
            Err(CatalogError::MissingSemantic)
        );
        let mut conflicting = parent.clone();
        std::sync::Arc::make_mut(&mut conflicting.storage).entries[0].schema_version = 2;
        assert_eq!(
            SemanticRegistry::from_ruleset_extending(
                &extended,
                namespace,
                &BTreeSet::new(),
                Some(&conflicting)
            ),
            Err(CatalogError::InvalidReference)
        );
    }
}
