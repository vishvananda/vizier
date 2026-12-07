//! Append-only construction and finalization of immutable catalog indexes.
use super::{
    AbilityDefinition, CardDefinition, CatalogError, ComponentDefinition, DefinitionCatalog,
    FaceDefId, FaceDefinition, ManaCostExpr, PrintingDefinition, SemanticRegistries,
    TokenDefinition,
};
use std::collections::BTreeMap;
use vizier_rules::Program;

/// Typed construction boundary used by offline content compilers.
///
/// Runtime consumers receive only the finished [`DefinitionCatalog`]. Keeping
/// construction behind this type lets compiler packages reuse the canonical
/// runtime model without exposing mutable catalog indexes.
#[doc(hidden)]
pub struct CatalogAssembler {
    catalog: DefinitionCatalog,
    indexed_prefix: Option<(usize, usize)>,
}

#[doc(hidden)]
impl CatalogAssembler {
    /// Reopens an owned catalog for assembly. Call [`Self::finish`] after
    /// editing its definitions to rebuild the immutable lookup indexes.
    #[must_use]
    pub fn from_catalog(catalog: DefinitionCatalog) -> Self {
        let indexed_prefix = catalog
            .indexes
            .matches(&catalog.cards, &catalog.abilities)
            .then_some((catalog.cards.len(), catalog.abilities.len()));
        Self {
            catalog,
            indexed_prefix,
        }
    }

    #[must_use]
    pub fn new(registries: SemanticRegistries) -> Self {
        Self {
            indexed_prefix: None,
            catalog: DefinitionCatalog {
                hash_cache: crate::catalog_hash_cache::CatalogHashCache::default(),
                dungeons: BTreeMap::new(),
                meld_pairs: BTreeMap::new(),
                cards: crate::CatalogTable::default(),
                faces: crate::CatalogTable::default(),
                abilities: crate::CatalogTable::default(),
                tokens: crate::CatalogTable::default(),
                costs: crate::CatalogTable::default(),
                programs: crate::ProgramTable::default(),
                components: crate::CatalogTable::default(),
                printings: crate::CatalogTable::default(),
                by_card_name_hash: crate::card_name_hash::index(&registries.card_names),
                registries,
                indexes: std::sync::Arc::new(crate::catalog_indexes::CatalogIndexes::default()),
            },
        }
    }

    #[must_use]
    pub const fn registries(&self) -> &SemanticRegistries {
        &self.catalog.registries
    }

    #[must_use]
    pub fn existing_card_by_name(&self, name: &str) -> Option<crate::CardDefId> {
        self.catalog.id_for_name(name)
    }

    #[must_use]
    pub fn card_count(&self) -> usize {
        self.catalog.cards.len()
    }

    #[must_use]
    pub fn face_count(&self) -> usize {
        self.catalog.faces.len()
    }

    #[must_use]
    pub fn ability_count(&self) -> usize {
        self.catalog.abilities.len()
    }

    #[must_use]
    pub fn token_count(&self) -> usize {
        self.catalog.tokens.len()
    }

    #[must_use]
    pub fn cost_count(&self) -> usize {
        self.catalog.costs.len()
    }

    #[must_use]
    pub fn program_count(&self) -> usize {
        self.catalog.programs.len()
    }

    #[must_use]
    pub fn component_count(&self) -> usize {
        self.catalog.components.len()
    }

    #[must_use]
    pub fn printing_count(&self) -> usize {
        self.catalog.printings.len()
    }

    #[must_use]
    pub fn face(&self, id: FaceDefId) -> Option<&FaceDefinition> {
        self.catalog.face(id)
    }

    pub fn insert_dungeon(
        &mut self,
        dungeon: crate::dungeon::DungeonDefinition,
    ) -> Result<(), CatalogError> {
        let card = dungeon.card();
        if self.catalog.dungeons.insert(card, dungeon).is_some() {
            return Err(CatalogError::InvalidReference);
        }
        Ok(())
    }

    pub fn push_card(&mut self, value: CardDefinition) {
        self.catalog.cards.push(value);
    }

    pub fn push_face(&mut self, value: FaceDefinition) {
        self.catalog.faces.push(value);
    }

    pub fn push_ability(&mut self, value: AbilityDefinition) {
        self.catalog.abilities.push(value);
    }

    pub fn push_token(&mut self, value: TokenDefinition) {
        self.catalog.tokens.push(value);
    }

    pub fn push_cost(&mut self, value: ManaCostExpr) {
        self.catalog.costs.push(value);
    }

    pub fn push_program(&mut self, value: Program) {
        self.catalog.programs.push(value);
    }

    pub fn append_programs(&mut self, values: &mut Vec<Program>) {
        self.catalog.programs.append(values);
    }

    pub fn push_component(&mut self, value: ComponentDefinition) {
        self.catalog.components.push(value);
    }

    pub fn push_printing(&mut self, value: PrintingDefinition) {
        self.catalog.printings.push(value);
    }

    /// Finishes immutable lookup indexes after every dense definition has
    /// been emitted.
    ///
    /// # Errors
    ///
    /// Refuses noncanonical card IDs, duplicate Oracle IDs or incomplete
    /// linked ability pairs. Rebuilds source-key lookups from the definitions.
    pub fn finish(mut self) -> Result<DefinitionCatalog, CatalogError> {
        if !self.catalog.has_dense_tables() {
            return Err(CatalogError::InvalidReference);
        }
        self.catalog.validate_ability_owners()?;
        let mut indexes = match self.indexed_prefix {
            Some((cards, _)) => self
                .catalog
                .indexes
                .extend_cards(&self.catalog.cards, cards)?,
            None => crate::catalog_indexes::CatalogIndexes::from_cards(&self.catalog.cards)?,
        };
        crate::dungeon_catalog::validate(&self.catalog)?;
        self.catalog.by_card_name_hash =
            crate::card_name_hash::index(&self.catalog.registries.card_names);
        indexes.finish_abilities(
            &self.catalog.abilities,
            self.indexed_prefix.map_or(0, |(_, abilities)| abilities),
        )?;
        self.catalog.indexes = std::sync::Arc::new(indexes);
        self.catalog.meld_pairs = crate::meld::index(&self.catalog)?;
        self.catalog.prepare_static_operations();
        Ok(self.catalog)
    }
}

#[cfg(test)]
#[path = "catalog_index_tests.rs"]
mod tests;
