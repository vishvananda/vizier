use super::fragments::TokenBuilder;

pub(super) fn append_suffix(
    output: &mut TokenBuilder,
    condition: crate::ActivationCondition,
) -> bool {
    if condition.value != crate::ActivationConditionValue::ActivatorCreatureTotalPower {
        return false;
    }
    output.text(" Activate only if creatures you control have total power ");
    output.text(condition.operand.to_string());
    output.text(" or greater.");
    true
}

pub(super) fn has_formidable_word(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    if !ability.activation.as_ref().is_some_and(|a| {
        a.conditions
            .iter()
            .any(|c| c.value == crate::ActivationConditionValue::ActivatorCreatureTotalPower)
    }) {
        return false;
    }
    let keywords = match ability.owner {
        crate::AbilityOwner::Face(id) => catalog.face(id).map(|face| &face.keywords),
        crate::AbilityOwner::Token(id) => catalog.token(id).map(|token| &token.keywords),
    };
    keywords.is_some_and(|keywords| {
        keywords.iter().any(|id| {
            catalog
                .registries
                .keywords
                .get(*id)
                .is_some_and(|entry| entry.external_id == "Formidable")
        })
    })
}
