use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn trigger(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                additional_events: vec![TriggerEventKind::BecomesBlocking],
                step: None,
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
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
            duration: None,
        },
        "trigger.attached_creature_attacks_or_blocks_controller_loses_life",
        "trigger.attached_combat_subject_controller_life_loss",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectSpec, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
    };

    pub(crate) fn attached_creature_controller_loses_life_on_attack_or_block() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "Whenever enchanted creature attacks or blocks, its controller loses 3 life.",
        );
        let syntax = &ability.syntax_form;
        let mechanic = &ability.mechanic_id;
        let ast = ability.ast;

        assert_eq!(
            syntax,
            "trigger.attached_creature_attacks_or_blocks_controller_loses_life"
        );
        assert_eq!(
            mechanic,
            "trigger.attached_combat_subject_controller_life_loss"
        );
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::AttackersDeclared
                    && trigger.additional_events == [TriggerEventKind::BecomesBlocking]
                    && trigger.subject == TriggerSubject::AttachedObject
                    && effects == [EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::LoseLife {
                            player: TriggerPlayer::SubjectController,
                            amount: 3,
                        }
                    }]
        ));
    }
}
