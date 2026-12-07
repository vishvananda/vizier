use crate::{
    EffectCondition, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
};

pub(super) fn lower(condition: &EffectCondition, negated: bool) -> Option<PermanentSetCondition> {
    let EffectCondition::SourceControllerGraveyardCardTypesAtLeast(count) = condition else {
        return None;
    };
    Some(PermanentSetCondition {
        negated,
        quantifier: PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(*count),
        predicate: PermanentSetPredicate::default(),
    })
}
