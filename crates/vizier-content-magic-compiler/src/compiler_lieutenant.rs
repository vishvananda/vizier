//! Lieutenant is an ability word. Its printed condition, not the label, owns
//! commander control, and ordinary typed effects own everything after the guard.
use crate::EffectCondition;

#[cfg(test)]
pub(crate) mod tests;

pub(crate) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    matches!(
        condition,
        EffectCondition::SourceControllerControlsOwnCommander
    )
    .then_some(crate::PermanentSetCondition {
        negated,
        predicate: crate::PermanentSetPredicate::default(),
        quantifier: crate::PermanentSetQuantifier::SourceControllerControlsOwnCommander,
    })
}
