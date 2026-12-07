//! Scale an attached object's characteristics by counters on its source.
use crate::{AbilityAst, EffectPrimitive, EffectSpec};

pub(crate) fn by_source_counter(
    selector: crate::StaticPermanentSelector,
    counter: crate::CounterKind,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            EffectPrimitive::ScaleCharacteristicsByCounters {
                changes: crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
                counter,
                selector,
                count_source: crate::ability_spec::CounterCountSource::Source,
            },
        )),
        "static.attached_source_counter_count",
        "continuous.source_counter_power_toughness",
    )
}
