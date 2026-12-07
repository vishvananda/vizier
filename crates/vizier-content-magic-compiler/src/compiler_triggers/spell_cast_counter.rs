//! Counter placement from the controller's selector-qualified casts.
use crate::{
    AbilityAst, CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec,
    TriggerControllerScope,
};

pub(crate) fn cast_counter(
    filter: crate::TargetSpecPredicate,
    counter: crate::CounterKind,
    optional: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        super::spell_cast::spell_cast_trigger_ast(
            filter,
            TriggerControllerScope::SourceController,
            None,
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            }),
        ),
        if optional {
            "trigger.cast_subtype_optional_counter"
        } else {
            "trigger.spell_cast_counter_source"
        },
        if optional {
            "trigger.cast_subtype_optional_counter"
        } else {
            "trigger.spell_cast_source_counter"
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
pub(crate) mod noncreature_tests;
