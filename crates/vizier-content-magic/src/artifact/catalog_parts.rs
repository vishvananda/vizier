//! Sparse row envelope around the existing canonical typed row codecs.
//! Only the parts loader admits these rows after merging and reference checks.
use super::{ArtifactError, Decoder, DefinitionCatalog, Encoder, SemanticRegistries};
use crate::CatalogTable;
use crate::catalog_closure::DefinitionRow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::artifact) struct CatalogKeys([Vec<usize>; 8]);
impl CatalogKeys {
    pub(super) fn table(&self, index: usize) -> &[usize] {
        &self.0[index]
    }
    pub(in crate::artifact) fn of(catalog: &DefinitionCatalog) -> Self {
        Self([
            catalog.cards.indices().collect(),
            catalog.faces.indices().collect(),
            catalog.abilities.indices().collect(),
            catalog.tokens.indices().collect(),
            catalog.costs.indices().collect(),
            catalog.programs.indices().collect(),
            catalog.components.indices().collect(),
            catalog.printings.indices().collect(),
        ])
    }
    fn encode(&self, encoder: &mut Encoder) -> Result<(), ArtifactError> {
        for table in &self.0 {
            encoder.len(table.len())?;
            for &key in table {
                encoder.u32(u32::try_from(key).map_err(|_| ArtifactError::Capacity)?);
            }
        }
        Ok(())
    }
    fn decode(decoder: &mut Decoder<'_>, bounds: &[usize; 8]) -> Result<Self, ArtifactError> {
        let mut keys: [Vec<usize>; 8] = std::array::from_fn(|_| Vec::new());
        for (keys, &bound) in keys.iter_mut().zip(bounds) {
            *keys = decoder.vec(|decoder| {
                let key = usize::try_from(decoder.u32()?).map_err(|_| ArtifactError::Capacity)?;
                if key >= bound {
                    return Err(ArtifactError::InvalidReference);
                }
                Ok(key)
            })?;
            if keys.windows(2).any(|pair| pair[0] >= pair[1]) {
                return Err(ArtifactError::InvalidReference);
            }
        }
        Ok(Self(keys))
    }
}

pub(in crate::artifact) fn bounds(catalog: &DefinitionCatalog) -> [usize; 8] {
    [
        catalog.cards.index_extent(),
        catalog.faces.index_extent(),
        catalog.abilities.index_extent(),
        catalog.tokens.index_extent(),
        catalog.costs.index_extent(),
        catalog.programs.index_extent(),
        catalog.components.index_extent(),
        catalog.printings.index_extent(),
    ]
}

pub(in crate::artifact) fn encode(catalog: &DefinitionCatalog) -> Result<Vec<u8>, ArtifactError> {
    check_ids(catalog)?;
    let mut encoder = Encoder::default();
    CatalogKeys::of(catalog).encode(&mut encoder)?;
    // Preserve authored identities without making official and authored rows ambiguous.
    let local = catalog.cards.iter().any(|card| card.local_id.is_some());
    encoder.bool(local);
    let base = super::encode_base_with(catalog, local, false)?;
    let payload = super::dungeons::encode_with(catalog, base)?;
    if payload.len() > crate::artifact::codec::MAX_SECTION_BYTES {
        return Err(ArtifactError::LimitExceeded);
    }
    encoder.bytes(&payload)?;
    Ok(encoder.finish())
}

pub(in crate::artifact) fn decode(
    bytes: &[u8],
    registries: &SemanticRegistries,
    bounds: &[usize; 8],
) -> Result<DefinitionCatalog, ArtifactError> {
    let mut decoder = Decoder::new(bytes)?;
    let keys = CatalogKeys::decode(&mut decoder, bounds)?;
    let local = decoder.bool()?;
    let length = usize::try_from(decoder.u32()?).map_err(|_| ArtifactError::Capacity)?;
    if length > crate::artifact::codec::MAX_SECTION_BYTES {
        return Err(ArtifactError::LimitExceeded);
    }
    let payload = decoder.raw(length)?;
    decoder.finish()?;
    let catalog = super::dungeons::decode_with(payload, |base| {
        super::finish::storage_catalog(
            super::decode_base_parts(base, local, Some(registries))?,
            Some(&keys),
        )
    })?;
    check_ids(&catalog)?;
    Ok(catalog)
}

fn check_ids(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
    macro_rules! check {
        ($table:expr) => {
            for (index, row) in $table.indexed() {
                super::check_id(row.id, index)?;
            }
        };
    }
    check!(catalog.cards);
    check!(catalog.faces);
    check!(catalog.abilities);
    check!(catalog.tokens);
    check!(catalog.components);
    check!(catalog.printings);
    Ok(())
}

pub(in crate::artifact) fn select(
    catalog: &DefinitionCatalog,
    rows: &BTreeSet<DefinitionRow>,
) -> Result<DefinitionCatalog, ArtifactError> {
    let mut keys: [Vec<usize>; 8] = std::array::from_fn(|_| Vec::new());
    for row in rows {
        let (table, index) = match row {
            DefinitionRow::Card(id) => (0, id.index()),
            DefinitionRow::Face(id) => (1, id.index()),
            DefinitionRow::Ability(id) => (2, id.index()),
            DefinitionRow::Token(id) => (3, id.index()),
            DefinitionRow::Cost(id) => (4, id.index()),
            DefinitionRow::Program(id) => (5, id.index()),
            DefinitionRow::Component(id) => (6, id.index()),
            DefinitionRow::Printing(id) => (7, id.index()),
        };
        keys[table].push(index as usize);
    }
    let error = |_| ArtifactError::InvalidReference;
    let mut result = DefinitionCatalog {
        registries: catalog.registries.clone(),
        cards: catalog.cards.select(&keys[0]).map_err(error)?,
        faces: catalog.faces.select(&keys[1]).map_err(error)?,
        abilities: catalog.abilities.select(&keys[2]).map_err(error)?,
        tokens: catalog.tokens.select(&keys[3]).map_err(error)?,
        costs: catalog.costs.select(&keys[4]).map_err(error)?,
        programs: catalog.programs.select(&keys[5]).map_err(error)?.into(),
        components: catalog.components.select(&keys[6]).map_err(error)?,
        printings: catalog.printings.select(&keys[7]).map_err(error)?,
        hash_cache: crate::catalog_hash_cache::CatalogHashCache::default(),
        indexes: std::sync::Arc::default(),
        by_card_name_hash: catalog.by_card_name_hash.clone(),
        card_name_shapes: catalog.card_name_shapes.clone(),
        meld_pairs: BTreeMap::new(),
        specialize_families: BTreeMap::new(),
        dungeons: BTreeMap::new(),
    };
    result.dungeons = catalog
        .dungeons
        .iter()
        .filter(|(id, _)| result.card(**id).is_some())
        .map(|(id, dungeon)| (*id, dungeon.clone()))
        .collect();
    Ok(result)
}

pub(in crate::artifact) struct Merge {
    catalog: DefinitionCatalog,
    cards: std::collections::BTreeMap<usize, crate::CardDefinition>,
    faces: std::collections::BTreeMap<usize, crate::FaceDefinition>,
    abilities: std::collections::BTreeMap<usize, crate::AbilityDefinition>,
    tokens: std::collections::BTreeMap<usize, crate::TokenDefinition>,
    costs: std::collections::BTreeMap<usize, crate::ManaCostExpr>,
    programs: std::collections::BTreeMap<usize, vizier_rules::Program>,
    components: std::collections::BTreeMap<usize, crate::ComponentDefinition>,
    printings: std::collections::BTreeMap<usize, crate::PrintingDefinition>,
}
impl Merge {
    pub(in crate::artifact) fn new(catalog: DefinitionCatalog) -> Result<Self, ArtifactError> {
        let mut result = Self {
            catalog: catalog.clone(),
            cards: BTreeMap::new(),
            faces: BTreeMap::new(),
            abilities: BTreeMap::new(),
            tokens: BTreeMap::new(),
            costs: BTreeMap::new(),
            programs: BTreeMap::new(),
            components: BTreeMap::new(),
            printings: BTreeMap::new(),
        };
        result.add(catalog)?;
        // Drop the source payloads after transfer. Registries and dungeon maps
        // stay shared; no full catalog is retained by a match merge.
        result.catalog.cards = CatalogTable::default();
        result.catalog.faces = CatalogTable::default();
        result.catalog.abilities = CatalogTable::default();
        result.catalog.tokens = CatalogTable::default();
        result.catalog.costs = CatalogTable::default();
        result.catalog.programs = crate::ProgramTable::default();
        result.catalog.components = CatalogTable::default();
        result.catalog.printings = CatalogTable::default();
        Ok(result)
    }
    pub(in crate::artifact) fn registries(&self) -> &SemanticRegistries {
        &self.catalog.registries
    }
    pub(in crate::artifact) fn add(
        &mut self,
        source: DefinitionCatalog,
    ) -> Result<(), ArtifactError> {
        merge_table(&mut self.cards, source.cards)?;
        merge_table(&mut self.faces, source.faces)?;
        merge_table(&mut self.abilities, source.abilities)?;
        merge_table(&mut self.tokens, source.tokens)?;
        merge_table(&mut self.costs, source.costs)?;
        merge_table(&mut self.programs, (*source.programs).clone())?;
        merge_table(&mut self.components, source.components)?;
        merge_table(&mut self.printings, source.printings)?;
        for (id, dungeon) in source.dungeons {
            if let Some(old) = self.catalog.dungeons.insert(id, dungeon.clone())
                && old != dungeon
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
        Ok(())
    }
    pub(in crate::artifact) fn finish(mut self) -> Result<DefinitionCatalog, ArtifactError> {
        macro_rules! table {
            ($field:ident) => {
                self.catalog.$field = CatalogTable::from_indexed(self.$field.into_iter().collect())
                    .map_err(|_| ArtifactError::InvalidReference)?
                    .into();
            };
        }
        table!(cards);
        table!(faces);
        table!(abilities);
        table!(tokens);
        table!(costs);
        table!(programs);
        table!(components);
        table!(printings);
        Ok(self.catalog)
    }
}
fn merge_table<T: Clone + Eq>(
    target: &mut std::collections::BTreeMap<usize, T>,
    source: CatalogTable<T>,
) -> Result<(), ArtifactError> {
    let keys: Vec<_> = source.indices().collect();
    for (id, row) in keys.into_iter().zip(source) {
        if let Some(old) = target.insert(id, row.clone())
            && old != row
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    Ok(())
}
