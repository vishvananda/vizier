//! Count-scaled modifiers over typed object selectors.
use crate::{AbilityAst, EffectSpec, StaticControllerScope, StaticObjectRelation};
use vizier_content_text::effect::CountBasis;
use vizier_rules::{Operation, QueryKind, ValueType};

pub(crate) fn other_controlled_subtype_pump(
    selector: crate::StaticPermanentSelector,
    count: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    counted_subtype(&count)?;
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            crate::EffectPrimitive::ScaleCharacteristics {
                count: CountBasis::SelectedObjects(count),
                changes: crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
                selector,
            },
        )),
        "static.other_controlled_subtype_count",
        "continuous.other_controlled_subtype_count",
    ))
}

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
    let mut program = crate::compiler_count_scaled::static_power_toughness_program(
        crate::CharacteristicCount::SourceControllerArtifacts,
        *power,
        *toughness,
    );
    let subtype_register = vizier_rules::Register::new(1, ValueType::Subtype);
    program.operations[0] = Operation::ConstSubtype {
        out: subtype_register,
        value: subtype.to_owned(),
    };
    let source = program.parameters[0];
    program.operations[1] = Operation::Query {
        out: vizier_rules::Register::new(2, ValueType::Int),
        kind: QueryKind::ObjectOtherControlledSubtypeCount,
        inputs: vec![source, subtype_register],
    };
    Some(program)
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
