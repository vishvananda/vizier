use crate::ability_spec::activated_effects;
use crate::{
    AbilityAst, DelayedObjectEvent, EffectRecipient, EffectSpec, TargetSpecPredicate,
    TriggerControllerScope,
};

pub(crate) fn delayed_spell_cast_counter(
    activation: crate::ActivationSpec,
    object_filter: TargetSpecPredicate,
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::CreateDelayedZoneChangeTrigger {
                event: DelayedObjectEvent::SpellCast {
                    controller_scope: TriggerControllerScope::SourceController,
                    object_filter: Box::new(object_filter),
                },
                subject: EffectRecipient::Source,
                effect: Box::new(EffectSpec::Primitive(
                    crate::EffectPrimitive::ChangeObjectCounters {
                        optional: false,
                        counter: Some(counter),
                        amount: crate::CounterChangeAmount::Fixed(1),
                        recipient: EffectRecipient::Source,
                    },
                )),
            }],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "activated.until_end_of_turn_spell_cast_counter",
        "trigger.delayed_spell_cast_counter",
    )
}
