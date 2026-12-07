use super::{
    fragments::{TokenBuilder, number},
    token::NumberStyle,
};

pub(super) fn append_suffix(
    output: &mut TokenBuilder,
    condition: crate::ActivationCondition,
) -> bool {
    if condition.value != crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount {
        return false;
    }
    output.text(" Activate only if you control ");
    match condition.comparison {
        vizier_rules::IntegerComparison::Equal => output.text("exactly "),
        vizier_rules::IntegerComparison::NotEqual => output.text("a number of "),
        vizier_rules::IntegerComparison::LessThan => output.text("fewer than "),
        vizier_rules::IntegerComparison::LessThanOrEqual => output.text("no more than "),
        vizier_rules::IntegerComparison::GreaterThan => output.text("more than "),
        vizier_rules::IntegerComparison::GreaterThanOrEqual => {}
    }
    output.token(number(condition.operand, NumberStyle::Word));
    if condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual {
        output.text(" or more");
    }
    output.text(" creatures with different powers.");
    true
}

pub(super) fn has_coven_word(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    if !ability.activation.as_ref().is_some_and(|activation| {
        activation.conditions.iter().any(|condition| {
            condition.value == crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
        })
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
                .is_some_and(|entry| entry.external_id == "Coven")
        })
    })
}
