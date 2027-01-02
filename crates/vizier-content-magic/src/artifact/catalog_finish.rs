use super::{
    AbilityDefinition, ArtifactError, CardDefinition, ComponentDefinition, DefinitionCatalog,
    FaceDefinition, ManaCostExpr, PrintingDefinition, Program, SemanticRegistries, TokenDefinition,
    require_id, require_ids, validate_catalog,
};

pub(super) struct DecodedCatalogParts {
    pub(super) registries: SemanticRegistries,
    pub(super) cards: Vec<CardDefinition>,
    pub(super) faces: Vec<FaceDefinition>,
    pub(super) abilities: Vec<AbilityDefinition>,
    pub(super) tokens: Vec<TokenDefinition>,
    pub(super) costs: Vec<ManaCostExpr>,
    pub(super) programs: Vec<Program>,
    pub(super) components: Vec<ComponentDefinition>,
    pub(super) printings: Vec<PrintingDefinition>,
}

pub(super) fn decoded_catalog(
    parts: DecodedCatalogParts,
) -> Result<DefinitionCatalog, ArtifactError> {
    let mut catalog = storage_catalog(parts, None)?;
    rebuild_indexes(&mut catalog)?;
    validate_catalog(&catalog)?;
    catalog.prepare_static_operations();
    Ok(catalog)
}

pub(super) fn rebuild_indexes(catalog: &mut DefinitionCatalog) -> Result<(), ArtifactError> {
    let mut indexes = crate::catalog_indexes::CatalogIndexes::from_sparse_cards(&catalog.cards)
        .map_err(|_| ArtifactError::InvalidReference)?;
    indexes
        .finish_abilities(&catalog.abilities, 0)
        .map_err(|_| ArtifactError::InvalidReference)?;
    catalog.indexes = std::sync::Arc::new(indexes);
    catalog.meld_pairs =
        crate::meld::index(catalog).map_err(|_| ArtifactError::InvalidReference)?;
    catalog.specialize_families =
        crate::specialize::index(catalog).map_err(|_| ArtifactError::InvalidReference)?;
    Ok(())
}

pub(super) fn storage_catalog(
    parts: DecodedCatalogParts,
    keys: Option<&super::parts::CatalogKeys>,
) -> Result<DefinitionCatalog, ArtifactError> {
    let DecodedCatalogParts {
        registries,
        cards,
        faces,
        abilities,
        tokens,
        costs,
        programs,
        components,
        printings,
    } = parts;
    let table = |index| keys.map(|keys| keys.table(index));
    Ok(DefinitionCatalog {
        hash_cache: crate::catalog_hash_cache::CatalogHashCache::default(),
        dungeons: std::collections::BTreeMap::new(),
        indexes: std::sync::Arc::default(),
        by_card_name_hash: crate::card_name_hash::index(&registries.card_names),
        card_name_shapes: None,
        meld_pairs: std::collections::BTreeMap::new(),
        specialize_families: std::collections::BTreeMap::new(),
        cards: keyed(cards, table(0))?,
        faces: keyed(faces, table(1))?,
        abilities: keyed(abilities, table(2))?,
        tokens: keyed(tokens, table(3))?,
        costs: keyed(costs, table(4))?,
        programs: keyed(programs, table(5))?.into(),
        components: keyed(components, table(6))?,
        printings: keyed(printings, table(7))?,
        registries,
    })
}
fn keyed<T>(rows: Vec<T>, keys: Option<&[usize]>) -> Result<crate::CatalogTable<T>, ArtifactError> {
    match keys {
        None => Ok(rows.into()),
        Some(keys) if keys.len() == rows.len() => {
            crate::CatalogTable::from_indexed(keys.iter().copied().zip(rows).collect())
                .map_err(|_| ArtifactError::InvalidReference)
        }
        Some(_) => Err(ArtifactError::InvalidReference),
    }
}

pub(super) fn validate_ability_programs(
    ability: &AbilityDefinition,
    program_count: &crate::ProgramTable,
    cost_count: &crate::CatalogTable<ManaCostExpr>,
) -> Result<(), ArtifactError> {
    for id in [
        ability.programs.condition,
        ability.programs.cost,
        ability.programs.resolution,
        ability.programs.replacement,
        ability.programs.event_body,
    ]
    .into_iter()
    .flatten()
    {
        require_id(id, program_count)?;
    }
    require_ids(&ability.programs.continuous, program_count)?;
    if let Some(cost) = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
    {
        require_id(cost, cost_count)?;
    }
    if let Some(adjustment) = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.cost_adjustment)
    {
        require_id(adjustment.program, program_count)?;
    }
    if let Some(value) = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.variable_mana_cost_value)
    {
        require_id(value.value.program, program_count)?;
    }
    if let Some(trigger) = &ability.trigger
        && let Some(program) = trigger.condition_program
    {
        require_id(program, program_count)?;
    }
    for contribution in &ability.static_contributions {
        require_id(contribution.program, program_count)?;
        if let Some(value) = contribution.value {
            require_id(value.program, program_count)?;
        }
    }
    Ok(())
}
