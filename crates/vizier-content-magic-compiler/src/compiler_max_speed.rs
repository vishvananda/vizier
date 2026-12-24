//! Max speed grants an ordinary ability while its controller's speed is four.
use crate::EffectCondition;

/// Lower into the same condition lane as other player-owned static conditions.
pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    matches!(condition, EffectCondition::SourceControllerMaxSpeed).then(|| {
        crate::PermanentSetCondition {
            negated,
            quantifier: crate::PermanentSetQuantifier::SourceControllerMaxSpeed,
            predicate: crate::PermanentSetPredicate::default(),
        }
    })
}
