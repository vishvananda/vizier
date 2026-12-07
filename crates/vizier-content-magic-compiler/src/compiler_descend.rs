//! Descend N is an ability word over the ordinary permanent-card graveyard condition.
use crate::EffectCondition;

pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    let EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(count) = condition
    else {
        return None;
    };
    Some(crate::PermanentSetCondition {
        quantifier:
            crate::PermanentSetQuantifier::SourceControllerGraveyardPermanentCardCountAtLeast(
                *count,
            ),
        predicate: crate::PermanentSetPredicate::default(),
        negated,
    })
}

#[cfg(test)]
#[path = "compiler_descend_tests.rs"]
pub(crate) mod tests;
