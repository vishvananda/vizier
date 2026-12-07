use crate::{AbilityDefinition, AbilityOwner, DefinitionCatalog};

/// The word decorates an ordinary activation, never an intrinsic keyword.
/// The typed costs, not this metadata, determine what can pay it.
pub(super) fn is_cohort(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    if !ability.activation.as_ref().is_some_and(|activation| activation.taps_source)
        || !ability.additional_costs.iter().any(|cost| matches!(cost,
            crate::AdditionalCostDefinition::TapPermanent(crate::TargetPredicate::PermanentCharacteristics { required_subtypes, controller: crate::TargetControllerRelation::SourceController, .. })
            if required_subtypes.iter().any(|id| catalog.registries.subtypes.get(*id).is_some_and(|entry| entry.external_id == "Ally"))
        ))
    {
        return false;
    }
    let keywords = match ability.owner {
        AbilityOwner::Face(id) => catalog.face(id).map(|face| &face.keywords),
        AbilityOwner::Token(id) => catalog.token(id).map(|token| &token.keywords),
    };
    keywords.is_some_and(|keywords| {
        keywords.iter().any(|keyword| {
            catalog
                .registries
                .keywords
                .get(*keyword)
                .is_some_and(|entry| entry.external_id == "Cohort")
        })
    })
}
