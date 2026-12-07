//! Interpret the locked teamwork announcement using ordinary target admission.
use vizier_content_magic::{
    NumberExpr, TargetComparison, TargetNumericComparison, TargetNumericValue, TargetObjectRole,
    TargetPredicate,
};

pub(super) fn effective(predicate: &TargetPredicate, paid: bool) -> Option<TargetPredicate> {
    let TargetPredicate::TeamworkConditionalManaValue { types, maximum } = predicate else {
        return None;
    };
    Some(if paid {
        TargetPredicate::PermanentTypes(types.clone())
    } else {
        TargetPredicate::ObjectNumericComparison(TargetNumericComparison {
            role: TargetObjectRole::Permanent,
            required_types: types.clone(),
            value: TargetNumericValue::ManaValue,
            comparison: TargetComparison::LessThanOrEqual,
            operand: NumberExpr::Constant(*maximum),
        })
    })
}
