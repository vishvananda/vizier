use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEffect, TriggerPlayer, TriggerSpec, TriggerStep, TriggerSubject,
};

type ParsedTrigger = (AbilityAst, &'static str, &'static str);

pub(crate) fn unblocked_attacker_removal() -> ParsedTrigger {
    (
        crate::ability_spec::trigger_ast(
            unblocked_trigger_spec(),
            vec![
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Source,
                },
                EffectSpec::ChangeCombatMembership {
                    kind: vizier_rules::CombatMembershipKind::Remove,
                    selection: crate::ObjectSetSelection::Single(crate::EffectRecipient::Source),
                },
            ],
        ),
        "trigger.source_attacks_unblocked_untap_remove",
        "trigger.attacker_unblocked_remove_from_combat",
    )
}

pub(crate) fn unblocked_gain_life(amount: i64) -> ParsedTrigger {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: crate::TriggerEventKind::AttackerUnblocked,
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
            },
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            }],
        ),
        "trigger.source_attacks_unblocked_gain_life",
        "trigger.attacker_unblocked_controller_life",
    )
}

fn unblocked_trigger_spec() -> TriggerSpec {
    TriggerSpec {
        event: crate::TriggerEventKind::AttackerUnblocked,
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
        subject: TriggerSubject::CombatAttacker,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(crate) fn upkeep_optional_sacrifice_or_tap_damage(
    permanent_type: crate::PermanentType,
    amount: i64,
) -> ParsedTrigger {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.resolution_sacrifice = Some(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: TargetSpecPredicate::PermanentTypes(vec![permanent_type]),
        controller: TriggerPlayer::AbilityController,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum: 0,
        effect_on: crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable,
    });
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: crate::EffectRecipient::Source,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount,
                    },
                },
            ],
        ),
        "trigger.upkeep_controller_may_sacrifice_permanent_or_tap_and_damage",
        "trigger.resolution_optional_sacrifice_or_effect",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_sacrifice_fallback_compiles_as_typed_resolution_axes() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Any Artifact Demon","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Creature — Phyrexian Demon","oracle_text":"Flying\nFirst strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you.","power":"6","toughness":"6","keywords":["Flying","First strike"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("optional upkeep sacrifice");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.mechanic_id == "trigger.resolution_optional_sacrifice_or_effect"
            })
            .expect("optional sacrifice ability");
        let sacrifice = ability
            .spec
            .resolution_sacrifice
            .as_ref()
            .expect("sacrifice metadata");
        assert_eq!(sacrifice.minimum, 0);
        assert_eq!(
            sacrifice.effect_on,
            crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
        );
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: crate::EffectRecipient::Source,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount: 2,
                    },
                },
            ]
        ));
        unblocked_attacker_removal_is_a_typed_combat_trigger();
    }

    fn unblocked_attacker_removal_is_a_typed_combat_trigger() {
        let (ast, _, _) = unblocked_attacker_removal();
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered ability");
        };
        assert!(matches!(
            effects.as_slice(),
            [
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Source,
                },
                EffectSpec::ChangeCombatMembership {
                    kind: vizier_rules::CombatMembershipKind::Remove,
                    selection: crate::ObjectSetSelection::Single(crate::EffectRecipient::Source),
                },
            ]
        ));
        assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
        assert_eq!(trigger.subject, TriggerSubject::CombatAttacker);
    }
}
