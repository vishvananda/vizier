//! Printed graveyard subtype qualification is linked to a canonical typed condition.
pub(super) fn link_conditions(
    activation: &crate::ActivationSpec,
    registries: &vizier_content_magic::SemanticRegistries,
) -> Result<Vec<vizier_content_magic::ActivationCondition>, vizier_content_magic::CatalogError> {
    let mut conditions = activation.conditions.clone();
    if let Some(subtype) = &activation.graveyard_subtype {
        conditions.push(vizier_content_magic::ActivationCondition {
            value: vizier_content_magic::ActivationConditionValue::ActivatorGraveyardSubtype(
                registries
                    .subtypes
                    .id_for(subtype)
                    .ok_or(vizier_content_magic::CatalogError::InvalidReference)?,
            ),
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        });
        conditions.sort_unstable();
    }
    Ok(conditions)
}
