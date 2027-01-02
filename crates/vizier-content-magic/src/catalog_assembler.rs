//! Append-only construction and finalization of immutable catalog indexes.
use super::row_ids::RowAllocation;
use super::{
    AbilityDefId, AbilityDefinition, CardDefId, CardDefinition, CatalogError, ComponentDefId,
    ComponentDefinition, CostExprId, DefinitionCatalog, FaceDefId, FaceDefinition, ManaCostExpr,
    PrintingDefinition, PrintingId, ProgramId, RowIds, RowTable, SemanticRegistries, TokenDefId,
    TokenDefinition,
};
use std::collections::BTreeMap;
use vizier_core::DenseId;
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
    /// Present for a link that records or keeps release row IDs.
    rows: Option<Box<RowAllocation>>,
    /// The release IDs of the cost and program rows, which hold no ID of their
    /// own, in the order of the rows.
    cost_ids: Vec<u32>,
    program_ids: Vec<u32>,
    /// The ID that [`Self::next_cost_id`] gave to the next pushed row.
    next_cost: Option<u32>,
    next_program: Option<u32>,
    /// The catalog is that of a release, so a table may keep its gaps.
    keeps_gaps: bool,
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
            rows: None,
            cost_ids: Vec::new(),
            program_ids: Vec::new(),
            next_cost: None,
            next_program: None,
            keeps_gaps: false,
        }
    }

    /// As [`Self::from_catalog`], for the catalog of a whole release, which may
    /// have a gap where its ledger reserves a gone row. Each new row takes an
    /// ID after the last row of its table.
    #[must_use]
    pub fn from_release(catalog: DefinitionCatalog) -> Self {
        Self {
            keeps_gaps: true,
            ..Self::from_catalog(catalog)
        }
    }

    /// Assembles with release row IDs. Each row keeps the ID that `ids` holds
    /// for its key, and a new key takes the next free ID of its table. With no
    /// IDs, each row takes the ID that a plain assembly gives it.
    #[must_use]
    pub fn with_row_ids(registries: SemanticRegistries, ids: RowIds) -> Self {
        let mut assembler = Self::new(registries);
        assembler.rows = Some(Box::new(RowAllocation::new(ids)));
        assembler
    }

    #[must_use]
    pub fn new(registries: SemanticRegistries) -> Self {
        Self {
            indexed_prefix: None,
            rows: None,
            cost_ids: Vec::new(),
            program_ids: Vec::new(),
            next_cost: None,
            next_program: None,
            keeps_gaps: false,
            catalog: DefinitionCatalog {
                hash_cache: crate::catalog_hash_cache::CatalogHashCache::default(),
                dungeons: BTreeMap::new(),
                meld_pairs: BTreeMap::new(),
                specialize_families: BTreeMap::new(),
                cards: crate::CatalogTable::default(),
                faces: crate::CatalogTable::default(),
                abilities: crate::CatalogTable::default(),
                tokens: crate::CatalogTable::default(),
                costs: crate::CatalogTable::default(),
                programs: crate::ProgramTable::default(),
                components: crate::CatalogTable::default(),
                printings: crate::CatalogTable::default(),
                by_card_name_hash: crate::card_name_hash::index(&registries.card_names),
                card_name_shapes: None,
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
        self.catalog.cards.index_extent()
    }

    #[must_use]
    pub fn face_count(&self) -> usize {
        self.catalog.faces.index_extent()
    }

    #[must_use]
    pub fn ability_count(&self) -> usize {
        self.catalog.abilities.index_extent()
    }

    #[must_use]
    pub fn token_count(&self) -> usize {
        self.catalog.tokens.index_extent()
    }

    #[must_use]
    pub fn cost_count(&self) -> usize {
        self.catalog.costs.index_extent()
    }

    #[must_use]
    pub fn program_count(&self) -> usize {
        self.catalog.programs.index_extent()
    }

    #[must_use]
    pub fn component_count(&self) -> usize {
        self.catalog.components.index_extent()
    }

    #[must_use]
    pub fn printing_count(&self) -> usize {
        self.catalog.printings.index_extent()
    }

    #[must_use]
    pub fn face(&self, id: FaceDefId) -> Option<&FaceDefinition> {
        if self.rows.is_some() {
            // A face asked for during assembly is one of the latest rows.
            return self.catalog.faces.iter().rev().find(|face| face.id == id);
        }
        self.catalog.face(id)
    }

    /// Names the owner of the rows that follow.
    pub fn begin_owner(&mut self, owner: &str) {
        if let Some(rows) = &mut self.rows {
            rows.begin_owner(owner);
        }
    }

    #[must_use]
    pub fn owner(&self) -> &str {
        self.rows.as_ref().map_or("", |rows| rows.owner())
    }

    fn next_row<K>(
        &mut self,
        table: RowTable,
        position: usize,
    ) -> Result<DenseId<K>, CatalogError> {
        let position = u32::try_from(position).map_err(|_| CatalogError::Capacity)?;
        Ok(DenseId::from_index(match &mut self.rows {
            Some(rows) => rows.next_row(table, position),
            None => position,
        }))
    }

    fn single_row<K>(
        &mut self,
        table: RowTable,
        owner: &str,
        position: usize,
    ) -> Result<DenseId<K>, CatalogError> {
        let position = u32::try_from(position).map_err(|_| CatalogError::Capacity)?;
        Ok(DenseId::from_index(match &mut self.rows {
            Some(rows) => rows.single_row(table, owner, position),
            None => position,
        }))
    }

    /// The ID of an owner's card, `offset` rows after the last pushed one.
    ///
    /// # Errors
    /// Refuses exhausted IDs.
    pub fn card_id(&mut self, owner: &str, offset: usize) -> Result<CardDefId, CatalogError> {
        self.single_row(
            RowTable::Card,
            owner,
            self.catalog.cards.index_extent() + offset,
        )
    }

    /// The ID of an owner's token, `offset` rows after the last pushed one.
    ///
    /// # Errors
    /// Refuses exhausted IDs.
    pub fn token_id(&mut self, owner: &str, offset: usize) -> Result<TokenDefId, CatalogError> {
        self.single_row(
            RowTable::Token,
            owner,
            self.catalog.tokens.index_extent() + offset,
        )
    }

    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_face_id(&mut self) -> Result<FaceDefId, CatalogError> {
        self.next_row(RowTable::Face, self.catalog.faces.index_extent())
    }

    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_ability_id(&mut self) -> Result<AbilityDefId, CatalogError> {
        self.next_row(RowTable::Ability, self.catalog.abilities.index_extent())
    }

    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_component_id(&mut self) -> Result<ComponentDefId, CatalogError> {
        self.next_row(RowTable::Component, self.catalog.components.index_extent())
    }

    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_printing_id(&mut self) -> Result<PrintingId, CatalogError> {
        self.next_row(RowTable::Printing, self.catalog.printings.index_extent())
    }

    /// The ID of the next pushed cost.
    ///
    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_cost_id(&mut self) -> Result<CostExprId, CatalogError> {
        let id: CostExprId = self.next_row(RowTable::Cost, self.catalog.costs.index_extent())?;
        self.next_cost = Some(id.index());
        Ok(id)
    }

    /// The ID of the next pushed program.
    ///
    /// # Errors
    /// Refuses exhausted IDs.
    pub fn next_program_id(&mut self) -> Result<ProgramId, CatalogError> {
        let id: ProgramId =
            self.next_row(RowTable::Program, self.catalog.programs.index_extent())?;
        self.next_program = Some(id.index());
        Ok(id)
    }

    /// The ID of a program that [`Self::push_reserved_program`] adds later, at
    /// `position` in a plain assembly.
    ///
    /// # Errors
    /// Refuses exhausted IDs.
    pub fn reserve_program_id(&mut self, position: usize) -> Result<ProgramId, CatalogError> {
        self.next_row(RowTable::Program, position)
    }

    #[must_use]
    pub const fn programs(&self) -> &crate::ProgramTable {
        &self.catalog.programs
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

    /// # Panics
    /// Panics past `u32::MAX` rows.
    pub fn push_cost(&mut self, value: ManaCostExpr) {
        if self.rows.is_some() {
            let id = self.next_cost.take().unwrap_or_else(|| {
                let id: Result<CostExprId, _> =
                    self.next_row(RowTable::Cost, self.catalog.costs.index_extent());
                id.expect("fewer than 2^32 cost rows").index()
            });
            self.cost_ids.push(id);
        }
        self.catalog.costs.push(value);
    }

    /// # Panics
    /// Panics past `u32::MAX` rows.
    pub fn push_program(&mut self, value: Program) {
        if self.rows.is_some() {
            let id = self.next_program.take().unwrap_or_else(|| {
                let id: Result<ProgramId, _> =
                    self.next_row(RowTable::Program, self.catalog.programs.index_extent());
                id.expect("fewer than 2^32 program rows").index()
            });
            self.program_ids.push(id);
        }
        self.catalog.programs.push(value);
    }

    /// Adds a program under the ID that [`Self::reserve_program_id`] gave.
    pub fn push_reserved_program(&mut self, id: ProgramId, value: Program) {
        if self.rows.is_some() {
            self.program_ids.push(id.index());
        }
        self.catalog.programs.push(value);
    }

    pub fn push_component(&mut self, value: ComponentDefinition) {
        self.catalog.components.push(value);
    }

    pub fn push_printing(&mut self, value: PrintingDefinition) {
        self.catalog.printings.push(value);
    }

    /// Finishes immutable lookup indexes after every definition has been
    /// emitted.
    ///
    /// # Errors
    ///
    /// Refuses noncanonical card IDs, duplicate Oracle IDs or incomplete
    /// linked ability pairs. Rebuilds source-key lookups from the definitions.
    pub fn finish(self) -> Result<DefinitionCatalog, CatalogError> {
        self.finish_with_row_ids().map(|(catalog, _)| catalog)
    }

    /// As [`Self::finish`], with the row IDs that the next link must keep. A
    /// catalog has gaps in a table only where a ledger reserves a gone row.
    ///
    /// # Errors
    ///
    /// As [`Self::finish`]; also refuses two rows with one ID.
    pub fn finish_with_row_ids(mut self) -> Result<(DefinitionCatalog, RowIds), CatalogError> {
        let ids = match self.rows.take() {
            Some(rows) => {
                if rows.keeps_ledger() {
                    self.place_rows_at_their_ids()?;
                }
                rows.into_ids()
            }
            None => RowIds::default(),
        };
        let dense = self.catalog.has_dense_tables();
        if !dense && ids.is_empty() && !self.keeps_gaps {
            return Err(CatalogError::InvalidReference);
        }
        self.catalog.validate_ability_owners()?;
        let mut indexes = match self.indexed_prefix {
            Some((cards, _)) => self
                .catalog
                .indexes
                .extend_cards(&self.catalog.cards, cards)?,
            None if self.catalog.cards.is_dense() => {
                crate::catalog_indexes::CatalogIndexes::from_cards(&self.catalog.cards)?
            }
            None => crate::catalog_indexes::CatalogIndexes::from_sparse_cards(&self.catalog.cards)?,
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
        self.catalog.specialize_families = crate::specialize::index(&self.catalog)?;
        self.catalog.prepare_static_operations();
        Ok((self.catalog, ids))
    }

    /// Moves each row from its place in emission order to its release ID.
    fn place_rows_at_their_ids(&mut self) -> Result<(), CatalogError> {
        fn table<T: Clone>(
            rows: &crate::CatalogTable<T>,
            id: impl Fn(usize, &T) -> u32,
        ) -> Result<crate::CatalogTable<T>, CatalogError> {
            let mut placed = rows
                .iter()
                .enumerate()
                .map(|(position, row)| {
                    usize::try_from(id(position, row))
                        .map(|id| (id, row.clone()))
                        .map_err(|_| CatalogError::Capacity)
                })
                .collect::<Result<Vec<_>, _>>()?;
            placed.sort_by_key(|(id, _)| *id);
            crate::CatalogTable::from_indexed(placed).map_err(|_| CatalogError::InvalidReference)
        }
        let catalog = &mut self.catalog;
        catalog.cards = table(&catalog.cards, |_, row| row.id.index())?;
        catalog.faces = table(&catalog.faces, |_, row| row.id.index())?;
        catalog.abilities = table(&catalog.abilities, |_, row| row.id.index())?;
        catalog.tokens = table(&catalog.tokens, |_, row| row.id.index())?;
        catalog.components = table(&catalog.components, |_, row| row.id.index())?;
        catalog.printings = table(&catalog.printings, |_, row| row.id.index())?;
        if self.cost_ids.len() != catalog.costs.len()
            || self.program_ids.len() != catalog.programs.len()
        {
            return Err(CatalogError::InvalidReference);
        }
        catalog.costs = table(&catalog.costs, |position, _| self.cost_ids[position])?;
        catalog.programs =
            table(&catalog.programs, |position, _| self.program_ids[position])?.into();
        Ok(())
    }
}

#[cfg(test)]
#[path = "catalog_index_tests.rs"]
mod tests;
