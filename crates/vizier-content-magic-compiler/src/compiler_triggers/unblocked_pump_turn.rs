use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn unblocked_pump(
    power: crate::NumberExpr,
    toughness: crate::NumberExpr,
    until_end_of_combat: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let (duration, syntax, mechanic) = if until_end_of_combat {
        (
            EffectDuration::UntilEndOfCombat,
            "trigger.source_attacks_unblocked_pump",
            "modify.source_power_toughness_combat_unblocked_eoc",
        )
    } else {
        (
            EffectDuration::UntilEndOfTurn,
            "trigger.source_attacks_unblocked_pump_turn",
            "modify.source_power_toughness_turn_unblocked",
        )
    };
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AttackerUnblocked,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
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
            effects: vec![EffectSpec::Pump {
                power,
                toughness,
                recipient: crate::EffectRecipient::Source,
            }],
            duration: Some(duration),
        },
        syntax,
        mechanic,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectSpec, NumberExpr, TriggerEventKind};

    pub(crate) fn unblocked_pump_retains_end_of_turn_duration() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Whenever this creature attacks and isn't blocked, it gets +1/+0 until end of turn.",
            "Creature — Goblin",
        );
        let AbilityAst::TriggeredEffects {
            trigger,
            duration,
            effects,
            ..
        } = &card.abilities[0].ast
        else {
            panic!("expected a triggered ability");
        };
        assert_eq!(trigger.event, TriggerEventKind::AttackerUnblocked);
        assert_eq!(*duration, Some(EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Pump {
                power: NumberExpr::Constant(1),
                toughness: NumberExpr::Constant(0),
                ..
            }]
        ));
    }
}
