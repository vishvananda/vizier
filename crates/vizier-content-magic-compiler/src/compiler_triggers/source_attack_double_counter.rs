//! Source attack trigger that doubles +1/+1 counters before a power check.

use crate::{
    AbilityAst, AbilityZone, CounterChangeAmount, CounterKind, EffectCondition, EffectPrimitive,
    EffectRecipient, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};

pub(crate) fn double_then_draw(minimum: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                observation_condition: None,
                event: TriggerEventKind::AttackersDeclared,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::SourceCount,
                    recipient: EffectRecipient::Source,
                }),
                EffectSpec::Conditional {
                    condition: EffectCondition::SourcePowerAtLeast(minimum),
                    effect: Box::new(EffectSpec::Primitive(EffectPrimitive::Draw {
                        count: crate::NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    })),
                    otherwise: None,
                },
            ],
            duration: None,
        },
        "trigger.source_attacks_double_counters_power_draw",
        "trigger.source_attacks_double_counters_power_draw",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, CounterChangeAmount, CounterKind, EffectCondition, EffectPrimitive, EffectSpec,
    };

    pub(crate) fn counter_doubling_checks_the_resulting_power_threshold() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Whenever this creature attacks, double the number of +1/+1 counters on it. Then if it has power ten or greater, draw a card.",
            "Creature — Plant",
        );
        let ast = &card.abilities[0].ast;
        let AbilityAst::TriggeredEffects { effects, .. } = ast else {
            panic!("triggered effects");
        };
        assert!(matches!(
            effects.as_slice(),
            [
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::SourceCount,
                    ..
                }),
                EffectSpec::Conditional {
                    condition: EffectCondition::SourcePowerAtLeast(10),
                    ..
                }
            ]
        ));
    }
}
