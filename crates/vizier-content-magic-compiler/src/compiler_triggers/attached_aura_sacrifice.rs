#[cfg(test)]
use crate::{
    AbilityAst, AbilityZone, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
    ZoneChangeReasonFilter,
};

#[cfg(test)]
pub(crate) fn attack_counter_threshold(threshold: u32) -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::AttackersDeclared,
        step: None,
        additional_events: Vec::new(),
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedObject,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: crate::CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AttachedObject,
                }),
                EffectSpec::Conditional {
                    condition:
                        crate::EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast {
                            counter: CounterKind::PlusOnePlusOne,
                            change: 1,
                            threshold,
                        },
                    effect: Box::new(EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice),
                    otherwise: None,
                },
            ],
            duration: None,
        },
        "trigger.attached_creature_attacks_counter_then_sacrifice_aura_at_threshold",
        "counter.change_attached_then_sacrifice_source_at_threshold",
    )
}

#[cfg(test)]
pub(crate) fn draw_after_sacrificing_source() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                additional_events: Vec::new(),
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: ZoneChangeReasonFilter::Sacrifice,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(2),
                recipient: EffectRecipient::AbilityController,
            })],
        ),
        "trigger.source_sacrificed_draw_two",
        "draw.controller_numeric",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, CounterKind, EffectPrimitive, EffectSpec, TriggerEventKind, TriggerSubject,
    };

    pub(crate) fn attached_creature_attack_adds_counter_then_sacrifices_aura_at_threshold() {
        let (ast, syntax, mechanic) = super::attack_counter_threshold(3);
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(
            syntax,
            "trigger.attached_creature_attacks_counter_then_sacrifice_aura_at_threshold"
        );
        assert_eq!(
            mechanic,
            "counter.change_attached_then_sacrifice_source_at_threshold"
        );
        assert_eq!(trigger.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert!(matches!(effects.as_slice(), [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: crate::EffectRecipient::AttachedObject,
            }),
            EffectSpec::Conditional {
                condition: crate::EffectCondition::AttachedObjectCounterCountAfterChangeAtLeast {
                    counter: CounterKind::PlusOnePlusOne,
                    change: 1,
                    threshold: 3,
                },
                effect,
                otherwise: None,
            }
        ] if matches!(effect.as_ref(), EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice)));
    }

    pub(crate) fn sacrificing_source_aura_triggers_two_draws() {
        let (ast, _, mechanic) = super::draw_after_sacrificing_source();
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(mechanic, "draw.controller_numeric");
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(
            trigger.zone_change_reason,
            crate::ZoneChangeReasonFilter::Sacrifice
        );
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(2),
                recipient: crate::EffectRecipient::AbilityController,
            })]
        ));
    }
}
