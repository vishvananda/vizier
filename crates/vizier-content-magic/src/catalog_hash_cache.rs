//! Exact immutable inputs for the canonical traversal. Retaining the table Arcs
//! prevents address reuse and forces every mutable access to detach before a hit.
use crate::{
    AbilityDefinition, CardDefId, CardDefinition, CatalogTable, ComponentDefinition,
    DefinitionCatalog, FaceDefinition, ManaCostExpr, PrintingDefinition, SemanticRegistries,
    TokenDefinition,
};
use std::sync::Mutex;
use vizier_core::Hash256;

#[derive(Default)]
pub(crate) struct CatalogHashCache(Mutex<Option<(Inputs, Hash256)>>);

impl std::fmt::Debug for CatalogHashCache {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CatalogHashCache")
            .finish_non_exhaustive()
    }
}

impl Clone for CatalogHashCache {
    fn clone(&self) -> Self {
        // An overlay gets its own cache; never retain an old overlay's rows.
        Self::default()
    }
}
impl PartialEq for CatalogHashCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for CatalogHashCache {}

#[derive(Debug)]
struct Inputs {
    cards: CatalogTable<CardDefinition>,
    faces: CatalogTable<FaceDefinition>,
    abilities: CatalogTable<AbilityDefinition>,
    tokens: CatalogTable<TokenDefinition>,
    costs: CatalogTable<ManaCostExpr>,
    programs: crate::ProgramTable,
    components: CatalogTable<ComponentDefinition>,
    printings: CatalogTable<PrintingDefinition>,
    registries: SemanticRegistries,
    dungeons: std::collections::BTreeMap<CardDefId, crate::dungeon::DungeonDefinition>,
}
impl Inputs {
    fn capture(catalog: &DefinitionCatalog) -> Self {
        Self {
            cards: catalog.cards.clone(),
            faces: catalog.faces.clone(),
            abilities: catalog.abilities.clone(),
            tokens: catalog.tokens.clone(),
            costs: catalog.costs.clone(),
            programs: catalog.programs.clone(),
            components: catalog.components.clone(),
            printings: catalog.printings.clone(),
            registries: catalog.registries.clone(),
            dungeons: catalog.dungeons.clone(),
        }
    }
    fn matches(&self, catalog: &DefinitionCatalog) -> bool {
        self.cards.shares_storage(&catalog.cards)
            && self.faces.shares_storage(&catalog.faces)
            && self.abilities.shares_storage(&catalog.abilities)
            && self.tokens.shares_storage(&catalog.tokens)
            && self.costs.shares_storage(&catalog.costs)
            && self.programs.shares_storage(&catalog.programs)
            && self.components.shares_storage(&catalog.components)
            && self.printings.shares_storage(&catalog.printings)
            && std::sync::Arc::ptr_eq(
                &self.registries.supertypes.storage,
                &catalog.registries.supertypes.storage,
            )
            && std::sync::Arc::ptr_eq(
                &self.registries.card_types.storage,
                &catalog.registries.card_types.storage,
            )
            && std::sync::Arc::ptr_eq(
                &self.registries.subtypes.storage,
                &catalog.registries.subtypes.storage,
            )
            && std::sync::Arc::ptr_eq(
                &self.registries.keywords.storage,
                &catalog.registries.keywords.storage,
            )
            && std::sync::Arc::ptr_eq(
                &self.registries.mechanics.storage,
                &catalog.registries.mechanics.storage,
            )
            && std::sync::Arc::ptr_eq(
                &self.registries.card_names.storage,
                &catalog.registries.card_names.storage,
            )
            && self.dungeons == catalog.dungeons
    }
}
impl CatalogHashCache {
    pub(crate) fn get_or_compute(&self, catalog: &DefinitionCatalog) -> Hash256 {
        let mut cached = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((inputs, hash)) = &*cached
            && inputs.matches(catalog)
        {
            return *hash;
        }
        let hash = catalog.compute_canonical_hash();
        *cached = Some((Inputs::capture(catalog), hash));
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_cache_tracks_every_input_and_matches_full_traversal() {
        let mut original = crate::load_cardpack(include_bytes!(
            "../../../fixtures/cardpacks/supported-playtest.vzc"
        ))
        .unwrap()
        .catalog;
        // This exercises hashing, not admission: one representative row per
        // input keeps exhaustive invalidation checks independent of catalog size.
        original.cards.truncate(1);
        original.faces.truncate(1);
        original.abilities.truncate(1);
        original.tokens.truncate(1);
        original.costs.truncate(1);
        original.programs.truncate(1);
        original.components.truncate(1);
        original.printings.truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.supertypes.storage)
            .entries
            .truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.card_types.storage)
            .entries
            .truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.subtypes.storage)
            .entries
            .truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.keywords.storage)
            .entries
            .truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.mechanics.storage)
            .entries
            .truncate(1);
        std::sync::Arc::make_mut(&mut original.registries.card_names.storage)
            .entries
            .truncate(1);
        let expected = original.compute_canonical_hash();
        assert_eq!(original.canonical_hash(), expected);
        assert_eq!(original.canonical_hash(), expected);
        let mut edited = original.clone();
        assert_eq!(edited, original);
        assert_eq!(edited.canonical_hash(), expected);
        let inputs = Inputs::capture(&edited);
        macro_rules! check_table {
            ($field:ident) => {{
                // Even a mutable borrow that leaves values unchanged must detach.
                let _ = edited.$field.as_mut_slice();
                assert!(!inputs.matches(&edited));
                assert_eq!(edited.canonical_hash(), edited.compute_canonical_hash());
                edited.$field.clear();
                assert_eq!(edited.canonical_hash(), edited.compute_canonical_hash());
                edited = original.clone();
                assert_eq!(edited.canonical_hash(), expected);
            }};
        }
        check_table!(cards);
        check_table!(faces);
        check_table!(abilities);
        check_table!(tokens);
        check_table!(costs);
        check_table!(programs);
        check_table!(components);
        check_table!(printings);
        macro_rules! check_registry {
            ($field:ident) => {{
                let registry = &mut edited.registries.$field;
                let storage = std::sync::Arc::make_mut(&mut registry.storage);
                storage.entries[0].schema_version += 1;
                assert!(!Inputs::capture(&original).matches(&edited));
                assert_ne!(edited.canonical_hash(), expected);
                assert_eq!(edited.canonical_hash(), edited.compute_canonical_hash());
                edited = original.clone();
                assert_eq!(edited.canonical_hash(), expected);
            }};
        }
        check_registry!(supertypes);
        check_registry!(card_types);
        check_registry!(subtypes);
        check_registry!(keywords);
        check_registry!(mechanics);
        check_registry!(card_names);
        // Value equality handles the sole non-Arc canonical input.
        let card = crate::CardDefId::from_index(0);
        let room = crate::dungeon::DungeonRoomId(0);
        edited.dungeons.insert(
            card,
            crate::dungeon::DungeonDefinition::new(
                card,
                room,
                room,
                vec![crate::dungeon::DungeonRoom {
                    label: "Only room".to_owned(),
                    id: room,
                    ability: crate::AbilityDefId::from_index(0),
                    exits: Vec::new(),
                }],
            )
            .unwrap(),
        );
        assert!(!Inputs::capture(&original).matches(&edited));
        assert_ne!(edited.canonical_hash(), expected);
        assert_eq!(edited.canonical_hash(), edited.compute_canonical_hash());
        assert_eq!(original.canonical_hash(), expected);
    }
}
