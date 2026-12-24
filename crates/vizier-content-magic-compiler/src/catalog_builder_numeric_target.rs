use super::super::{CatalogError, SemanticRegistries, card_type_ids};
use vizier_content_magic::{
    TargetComparison, TargetNumericComparison, TargetNumericValue, TargetObjectRole,
    TargetPredicate,
};

pub(super) fn target(
    registries: &SemanticRegistries,
    comparison: &crate::TargetSpecNumericComparison,
) -> Result<TargetPredicate, CatalogError> {
    Ok(TargetPredicate::ObjectNumericComparison(
        TargetNumericComparison {
            role: match comparison.role {
                crate::TargetSpecObjectRole::Spell => TargetObjectRole::Spell,
                crate::TargetSpecObjectRole::Permanent => TargetObjectRole::Permanent,
            },
            required_types: card_type_ids(registries, &comparison.required_types)?,
            value: match comparison.value {
                crate::TargetSpecNumericValue::ManaValue => TargetNumericValue::ManaValue,
                crate::TargetSpecNumericValue::Power => TargetNumericValue::Power,
                crate::TargetSpecNumericValue::Toughness => TargetNumericValue::Toughness,
                crate::TargetSpecNumericValue::Counter(kind) => TargetNumericValue::Counter(kind),
            },
            comparison: match comparison.comparison {
                crate::TargetSpecComparison::LessThan => TargetComparison::LessThan,
                crate::TargetSpecComparison::LessThanOrEqual => TargetComparison::LessThanOrEqual,
                crate::TargetSpecComparison::Equal => TargetComparison::Equal,
                crate::TargetSpecComparison::GreaterThanOrEqual => {
                    TargetComparison::GreaterThanOrEqual
                }
            },
            operand: comparison.operand.clone(),
        },
    ))
}
