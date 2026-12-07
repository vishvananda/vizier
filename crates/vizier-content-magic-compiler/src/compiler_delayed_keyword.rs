use vizier_rules::ScheduleBoundaryKind;

use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    TargetSpecPredicate,
};

pub(super) fn target_damage_history_rules(
    activation: crate::ActivationSpec,
    target: TargetSpecPredicate,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    let ast = AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets: vec![crate::ability_spec::one(target)],
        mode_choice: None,
        effects: vec![
            EffectSpec::Pump {
                power: crate::NumberExpr::Constant(power),
                toughness: crate::NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Target,
            },
            EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantRegenerateDamagedBySource,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            },
            EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            },
            EffectSpec::CreateDelayedZoneChangeTrigger {
                event: crate::DelayedObjectEvent::ZoneChange {
                    from_zone: AbilityZone::Battlefield,
                    to_zone: AbilityZone::Any,
                },
                subject: EffectRecipient::Target,
                effect: Box::new(EffectSpec::SacrificeBoundObject),
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
    };
    (
        ast,
        "activated.target_pump_damage_history_and_exile",
        "continuous.target_pump_damage_history_and_exile",
    )
}

pub(crate) fn target_pump_keyword_and_mutual_sacrifice(
    activation: crate::ActivationSpec,
    target: TargetSpecPredicate,
    power: i64,
    toughness: i64,
    keyword: GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    let effects = vec![
        EffectSpec::Pump {
            power: crate::NumberExpr::Constant(power),
            toughness: crate::NumberExpr::Constant(toughness),
            recipient: EffectRecipient::Target,
        },
        EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange {
                from_zone: AbilityZone::Battlefield,
                to_zone: AbilityZone::Any,
            },
            subject: EffectRecipient::Target,
            effect: Box::new(EffectSpec::SacrificeBoundObject),
        },
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange {
                from_zone: AbilityZone::Battlefield,
                to_zone: AbilityZone::Any,
            },
            subject: EffectRecipient::Source,
            effect: Box::new(EffectSpec::SacrificeBoundObject),
        },
    ];
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            effects,
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_pump_keyword_and_mutual_sacrifice",
        "continuous.target_pump_keyword_and_mutual_sacrifice",
    )
}

pub(crate) fn target_keyword_and_sacrifice(
    activation: crate::ActivationSpec,
    target: crate::TargetSpecPredicate,
    keyword: GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Target,
                        action: crate::ScheduledObjectAction::SacrificeByAbilityController,
                    },
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_grant_keyword_and_sacrifice_next_end_step",
        "continuous.grant_keyword_and_delayed_sacrifice",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TriggerControllerScope, TriggerStep};

    fn compile_primary(text: &str, type_line: &str) -> crate::CompiledAbility {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a48",
            "name": "Generic Delayed Ability Source",
            "layout": "normal",
            "mana_cost": "{3}",
            "type_line": type_line,
            "power": "2",
            "toughness": "3",
            "oracle_text": text,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        card.abilities.into_iter().next().expect("primary ability")
    }

    #[test]
    fn step_target_keyword_clause_is_composed_from_typed_parts() {
        let clause = "At the beginning of your upkeep, target non-Wall creature an opponent controls gains forestwalk until your next upkeep.";
        let ability = compile_primary(clause, "Creature");
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, targets, effects, duration, .. }
                if trigger.step == Some(TriggerStep::Upkeep)
                    && trigger.controller_scope == TriggerControllerScope::SourceController
                    && matches!(targets.as_slice(), [crate::TargetSpec {
                        predicate: TargetSpecPredicate::PermanentCharacteristics {
                            excluded_subtypes,
                            controller: crate::TargetSpecControllerRelation::OpponentOfSourceController,
                            ..
                        },
                        ..
                    }] if excluded_subtypes == &["Wall"])
                    && matches!(effects.as_slice(), [EffectSpec::GrantKeyword {
                        keyword: GrantedKeyword::Forestwalk,
                        recipient: EffectRecipient::Target,
                    }])
                    && duration == Some(EffectDuration::UntilNextStep {
                        player: vizier_rules::DurationPlayer::EffectController,
                        step: vizier_rules::DurationStep::Upkeep,
                    })
        ));
        assert_eq!(ability.syntax_form, "trigger.step_grant_keyword");
        assert_eq!(ability.mechanic_id, "continuous.grant_keyword");
    }

    #[test]
    fn beginning_of_combat_source_keyword_uses_the_same_typed_axes() {
        let clause = "At the beginning of combat on your turn, this creature gains banding until end of combat.";
        let ability = compile_primary(clause, "Creature");
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, targets, effects, duration, .. }
                if trigger.step == Some(TriggerStep::BeginningOfCombat)
                    && targets.is_empty()
                    && matches!(effects.as_slice(), [EffectSpec::GrantKeyword {
                        keyword: GrantedKeyword::Banding,
                        recipient: EffectRecipient::Source,
                    }])
                    && duration == Some(EffectDuration::UntilEndOfCombat)
        ));
        assert_eq!(ability.syntax_form, "trigger.step_grant_keyword");
        assert_eq!(ability.mechanic_id, "continuous.grant_keyword");
    }

    #[test]
    fn target_pump_sacrifices_keep_typed_delayed_bindings() {
        let ability = compile_primary(
            "{3}, {T}: Target creature you control gets +3/+3 until end of turn. Its controller sacrifices it at the beginning of the next end step.",
            "Artifact",
        );
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::ActivatedEffects {
                effects,
                duration: Some(EffectDuration::UntilEndOfTurn),
                ..
            } if matches!(effects.as_slice(), [
                EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(3),
                    toughness: crate::NumberExpr::Constant(3),
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind {
                        step: vizier_rules::ScheduleStep::End,
                        player: None,
                    },
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::SacrificeByObjectController,
                },
            },
            ])
        ));
        assert_eq!(
            ability.syntax_form,
            "activated.target_pump_and_sacrifice_next_end_step"
        );
        assert_eq!(
            ability.mechanic_id,
            "continuous.target_pump_and_delayed_sacrifice"
        );

        let source = r#"{"oracle_id":"a1f6df2a-fc97-44d4-a0d1-902d8df94002","name":"Kjeldoran Elite Guard","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Soldier","oracle_text":"{T}: Target creature gets +2/+2 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat.","power":"2","toughness":"2"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("combat-only pump");
        let activated = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.mechanic_id == "continuous.target_pump_and_delayed_source_sacrifice"
            })
            .expect("combat-only activated ability");
        assert!(matches!(
            activated.spec.effects.as_slice(),
            [
                EffectSpec::Pump { .. },
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: crate::DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone: AbilityZone::Any,
                    },
                    subject: EffectRecipient::Target,
                    effect,
                },
            ] if matches!(effect.as_ref(), EffectSpec::SacrificeBoundObject)
        ));
        let activation = activated.spec.activation.as_ref().expect("activation");
        assert_eq!(activation.timing, crate::ActivationTiming::Combat);
        assert!(activation.taps_source);
    }

    #[test]
    fn target_death_source_destroy_compiles_without_card_identity_dispatch() {
        let ability = compile_primary(
            "{2}, {T}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact.",
            "Artifact",
        );
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.taps_source
                    && matches!(effects.as_slice(), [
                        EffectSpec::GrantKeyword { keyword: GrantedKeyword::Islandwalk, .. },
                        EffectSpec::CreateDelayedZoneChangeTrigger {
                            event: crate::DelayedObjectEvent::ZoneChange {
                                from_zone: AbilityZone::Battlefield,
                                to_zone: AbilityZone::Graveyard,
                            },
                            subject: EffectRecipient::Target,
                            ..
                        }
                    ])
        ));
        assert_eq!(
            ability.syntax_form,
            "activated.grant_keyword_and_destroy_source_when_target_dies"
        );
        assert_eq!(
            ability.mechanic_id,
            "continuous.grant_keyword_and_delayed_source_destroy_on_target_death"
        );
        source_leaves_delayed_target_destroy_keeps_no_regeneration_typed();
    }

    fn source_leaves_delayed_target_destroy_keeps_no_regeneration_typed() {
        let compiled = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000987","name":"Generic Source Release Barge","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{3}: Target creature gains islandwalk until end of turn. When this artifact leaves the battlefield this turn, destroy that creature. A creature destroyed this way can't be regenerated."}"#,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("source-release schedule");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects {
                effects,
                duration: Some(EffectDuration::UntilEndOfTurn),
                ..
            } if matches!(effects.as_slice(), [
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Islandwalk,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: crate::DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone: AbilityZone::Any,
                    },
                    subject: EffectRecipient::Source,
                    effect,
                },
            ] if matches!(effect.as_ref(), EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: false,
            }))
        ));
        assert_eq!(
            ability.syntax_form,
            "activated.grant_keyword_and_destroy_target_when_source_leaves"
        );
        assert_eq!(
            ability.mechanic_id,
            "continuous.grant_keyword_and_delayed_target_destroy_on_source_leaves"
        );
        let program = &ability.program;
        assert_eq!(program.parameters.len(), 3);
        assert_eq!(program.captures.len(), 2);
        assert!(matches!(
            program.operations.as_slice(),
            [
                vizier_rules::Operation::ValidateTarget { .. },
                vizier_rules::Operation::Capture { capture_tag: 0, .. },
                vizier_rules::Operation::Capture { capture_tag: 1, .. },
                vizier_rules::Operation::ConstDuration { .. },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                },
                vizier_rules::Operation::AsTarget { .. },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                    ..
                },
                vizier_rules::Operation::Return,
            ]
        ));
    }

    #[test]
    fn target_sacrifice_and_mutual_sacrifice_keep_typed_delayed_bindings() {
        let sacrifice = compile_primary(
            "{U}{U}: Target creature you control gains flying until end of turn. Sacrifice it at the beginning of the next end step.",
            "Creature",
        );
        let ast = sacrifice.ast;
        assert!(matches!(
            ast,
            AbilityAst::ActivatedEffects { effects, .. }
                if matches!(effects.as_slice(), [
                    EffectSpec::GrantKeyword {
                        keyword: GrantedKeyword::Flying,
                        recipient: EffectRecipient::Target,
                    },
                    EffectSpec::ScheduleEffect {

                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::SacrificeByAbilityController,
                },
                ..
            },
                ])
        ));
        assert_eq!(
            sacrifice.syntax_form,
            "activated.target_grant_keyword_and_sacrifice_next_end_step"
        );
        assert_eq!(
            sacrifice.mechanic_id,
            "continuous.grant_keyword_and_delayed_sacrifice"
        );

        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Mutual Mount","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Horse","oracle_text":"Flying\n{T}: Target creature you control with toughness 2 or less gets +1/+1 and gains flying until end of turn. When this creature leaves the battlefield this turn, sacrifice that creature. When the creature leaves the battlefield this turn, sacrifice this creature.","power":"1","toughness":"1","keywords":["Flying"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("mutual schedule");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("primary and linked definitions")
        };
        let AbilityAst::ActivatedEffects {
            targets, effects, ..
        } = &primary.ast
        else {
            panic!("activated effects")
        };
        assert!(matches!(
            targets.as_slice(),
            [crate::TargetSpec {
                predicate: TargetSpecPredicate::CreatureToughnessAtMost {
                    maximum: 2,
                    controller: crate::TargetSpecControllerRelation::SourceController,
                },
                ..
            }]
        ));
        assert!(matches!(
            effects.as_slice(),
            [
                EffectSpec::Pump { .. },
                EffectSpec::GrantKeyword { .. },
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: crate::DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone: AbilityZone::Any,
                    },
                    subject: EffectRecipient::Target,
                    effect,
                },
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: crate::DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone: AbilityZone::Any,
                    },
                    subject: EffectRecipient::Source,
                    effect: second_effect,
                },
            ] if matches!(effect.as_ref(), EffectSpec::SacrificeBoundObject)
                && matches!(second_effect.as_ref(), EffectSpec::SacrificeBoundObject)
        ));
        assert_eq!(
            primary
                .program
                .operations
                .iter()
                .filter(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                        ..
                    }
                ))
                .count(),
            2
        );
        // Either registration binds the same pair. Only a surviving object
        // controlled by the linked trigger's controller can be sacrificed.
        let [first, second, controller] = linked.program.parameters.as_slice() else {
            panic!("paired object and controller parameters")
        };
        assert!(matches!(
            linked.program.operations.as_slice(),
            [
                vizier_rules::Operation::Select {
                    out: candidates,
                    selector: vizier_rules::SelectorKind::ObjectsFromPair,
                    inputs: pair,
                    ..
                },
                vizier_rules::Operation::Select {
                    out: eligible,
                    selector: vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer,
                    inputs: filter,
                    ..
                },
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::BatchSacrifice,
                    inputs,
                    ..
                },
                vizier_rules::Operation::Return,
            ] if pair.as_slice() == [*first, *second]
                && filter.as_slice() == [*candidates, *controller]
                && inputs.as_slice() == [*eligible]
        ));
    }

    #[test]
    fn clause_lowers_to_typed_temporary_keyword_and_scheduled_destroy() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000040","name":"Rules Giant","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Giant","oracle_text":"{T}: Target creature you control with toughness less than this creature's power gains flying until end of turn. Destroy that creature at the beginning of the next end step.","power":"3","toughness":"4"}"#;
        let compiled = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_json_line(source, &ruleset)
            .expect("scheduled keyword");
        let [primary, linked] = compiled.abilities.as_slice() else {
            panic!("expected primary and linked definitions");
        };
        assert!(
            primary
                .spec
                .activation
                .as_ref()
                .expect("activation")
                .taps_source
        );
        assert_eq!(primary.spec.duration, Some(EffectDuration::UntilEndOfTurn));
        assert!(matches!(
            primary.spec.effects.as_slice(),
            [
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Flying,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind {
                        step: vizier_rules::ScheduleStep::End,
                        player: None
                    },
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Target,
                        action: crate::ScheduledObjectAction::Destroy { condition: None },
                    },
                },
            ]
        ));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(primary.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ScheduleProgram,
                ..
            }
        )));
        assert!(
            primary
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
        assert_eq!(
            primary
                .continuous_programs
                .iter()
                .map(crate::decode_static_operation)
                .collect::<Vec<_>>(),
            [Ok(crate::StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword: GrantedKeyword::Flying,
            })]
        );
        assert!(linked.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            }
        )));
        assert_eq!(
            linked
                .spec
                .trigger
                .as_ref()
                .and_then(|trigger| trigger.step),
            Some(crate::TriggerStep::End)
        );
    }
}
