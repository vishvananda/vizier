use crate::{
    CatalogError, EffectCondition, PermanentSetCondition, PermanentSetQuantifier,
    SemanticRegistries,
};

pub(super) fn lower_count(
    registries: &SemanticRegistries,
    condition: &EffectCondition,
    negated: bool,
) -> Option<Result<PermanentSetCondition, CatalogError>> {
    let EffectCondition::ObjectSetCountAtLeast { selector, count } = condition else {
        return None;
    };
    Some(
        crate::compiler_permanent_condition::lower(
            registries,
            &EffectCondition::ObjectSetNonEmpty(selector.clone()),
        )
        .map(|mut lowered| {
            lowered.negated = negated;
            lowered.quantifier = PermanentSetQuantifier::CountAtLeast(*count);
            lowered
        }),
    )
}
