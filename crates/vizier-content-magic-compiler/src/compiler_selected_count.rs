//! Count-scaled modifiers over typed object selectors.
use crate::compiler_count_scaled::{Measure, counted_pump};
use crate::{EffectSpec, StaticControllerScope, StaticObjectRelation};
use vizier_content_text::effect::CountBasis;

fn counted_subtype(count: &crate::StaticPermanentSelector) -> Option<&str> {
    let [subtype] = count.subtypes.as_slice() else {
        return None;
    };
    let mut expected = crate::compiler_static_power_toughness::creature_selector(None);
    expected.permanent_types.clear();
    expected.subtypes = vec![subtype.clone()];
    expected.controller = StaticControllerScope::SourceController;
    expected.object_relation = StaticObjectRelation::OtherThanSource;
    (count == &expected).then_some(subtype.as_str())
}

pub(super) fn lower_static(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
        count: CountBasis::SelectedObjects(count),
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                ..
            },
        selector,
    }) = effect
    else {
        return None;
    };
    let subtype = counted_subtype(count)?;
    (selector == &crate::compiler_static::haste::source_creature_selector()).then_some(())?;
    Some(counted_pump(
        &Measure::OtherControlledSubtype(subtype.to_owned()),
        *power,
        *toughness,
    ))
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristics {
        count: CountBasis::SelectedObjects(count),
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                ..
            },
        selector,
    }) = effect
    else {
        return false;
    };
    hash.extended_tag(
        crate::semantic_tag::continuous::EFFECT_SELECTED_COUNT_SCALED_POWER_TOUGHNESS,
    );
    hash.i64(*power);
    hash.i64(*toughness);
    crate::hash::hash_static_selector(hash, count);
    crate::hash::hash_static_selector(hash, selector);
    true
}

#[cfg(test)]
pub(crate) mod tests;
