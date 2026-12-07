//! A source Aura entering places a fixed counter on its enchanted creature.

use crate::{AbilityAst, CounterChangeAmount, EffectRecipient, EffectSpec};

pub(crate) fn put_on_attachment(
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::enter_draw::source_entry_effects(
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(counter),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AttachedObject,
                },
            )],
            Vec::new(),
        ),
        "trigger.source_enters_attached_counter",
        "counter.source_entry_attached_object",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, CounterChangeAmount, EffectRecipient, EffectSpec, TriggerSubject};

    pub(crate) fn aura_entry_places_the_counter_on_its_attached_creature() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When this Aura enters, put a +1/+1 counter on enchanted creature.",
        );
        let ast = ability.ast;
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected trigger");
        };
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(crate::CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AttachedObject,
                }
            )]
        ));
    }
}
