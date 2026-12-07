use super::{ArtifactError, DefinitionCatalog, FaceDefinition};

pub(super) fn validate(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
) -> Result<(), ArtifactError> {
    let Some(mutate) = face.mutate else {
        return Ok(());
    };
    let cost = catalog
        .cost(mutate.cost)
        .ok_or(ArtifactError::InvalidReference)?;
    let creature = catalog
        .registries
        .card_types
        .id_for(crate::PermanentType::Creature.oracle_name())
        .ok_or(ArtifactError::InvalidReference)?;
    if cost.symbols.is_empty() || !face.type_line.card_types.contains(&creature) {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}
