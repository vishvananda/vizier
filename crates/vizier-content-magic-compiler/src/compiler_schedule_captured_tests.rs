use super::*;
use crate::{
    EffectRecipient, EffectSpec, GrantedKeyword, NumberExpr, ReminderPolicy, RulesTextRenderer,
};

fn structured(ast: AbilityAst) -> Result<crate::CompiledCard, Box<crate::CardCoverage>> {
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-000000000328","name":"Typed Scheduled Creature","layout":"normal","type_line":"Creature","power":"2","toughness":"3"}"#).unwrap();
    crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &crate::default_ruleset().unwrap(),
    )
}

fn ability(
    target: bool,
    effects: Vec<EffectSpec>,
    duration: EffectDuration,
    tracked: bool,
) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(
        crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Generic(1)],
        },
        false,
    );
    if tracked {
        activation.tracking = crate::ActivationTracking::ThisAbilityThisTurn;
    }
    crate::ability_spec::activated_effects(
        activation,
        if target {
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )]
        } else {
            vec![]
        },
        effects,
        Some(duration),
    )
}

fn parts(kind: u8, recipient: EffectRecipient, duration: &EffectDuration) -> Vec<EffectSpec> {
    let mut effects = match kind {
        0 => vec![EffectSpec::Pump {
            power: NumberExpr::Constant(2),
            toughness: NumberExpr::Constant(3),
            recipient,
        }],
        1 => vec![EffectSpec::PumpPowerByTargetPower { recipient }],
        2 => vec![],
        3 => {
            return vec![EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                recipient,
                duration: duration.clone(),
            }];
        }
        4 => {
            return vec![EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantBlock,
                recipient,
                duration: duration.clone(),
            }];
        }
        _ => unreachable!(),
    };
    effects.extend(
        [GrantedKeyword::Flying, GrantedKeyword::Trample]
            .map(|keyword| EffectSpec::GrantKeyword { keyword, recipient }),
    );
    effects
}

fn rendered(card: crate::CompiledCard) -> (crate::DefinitionCatalog, String) {
    let ruleset = crate::ruleset_for_cards(
        &crate::default_ruleset().unwrap(),
        std::slice::from_ref(&card),
    )
    .unwrap();
    let catalog = crate::build_catalog(vec![card], &ruleset).unwrap();
    let text = render(&catalog);
    (catalog, text)
}

fn render(catalog: &crate::DefinitionCatalog) -> String {
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    report.plain_text(catalog).unwrap()
}

fn durations() -> [EffectDuration; 3] {
    [
        EffectDuration::UntilEndOfTurn,
        EffectDuration::UntilEndOfCombat,
        EffectDuration::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        },
    ]
}

fn boundaries() -> [(ScheduleBoundaryKind, &'static str); 6] {
    [
        (
            ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            "the next end step",
        ),
        (
            ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::Draw),
            "the next draw step",
        ),
        (
            ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
            "the next end of combat step",
        ),
        (
            ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw),
            "your next draw step",
        ),
        (
            ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::End),
            "your next end step",
        ),
        (
            ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::EndOfCombat),
            "your next end of combat step",
        ),
    ]
}

#[test]
fn captured_target_schedules_cross_effect_condition_boundary_and_duration() {
    for mode in 0..3 {
        for kind in 0..5 {
            for duration in durations() {
                for (boundary, boundary_text) in boundaries() {
                    for condition in [
                        None,
                        Some(EffectCondition::ObjectAttackedThisTurn),
                        Some(EffectCondition::ObjectDidNotAttackThisTurn),
                    ] {
                        let mut effects = parts(kind, EffectRecipient::Target, &duration);
                        let delayed = EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: crate::ScheduledPayload::CapturedObject {
                                subject: crate::EffectRecipient::Target,
                                action: crate::ScheduledObjectAction::Destroy {
                                    condition: condition.clone(),
                                },
                            },
                        };
                        effects.push(if mode == 1 {
                            EffectSpec::Conditional {
                                condition: EffectCondition::AbilityActivationsThisTurnAtLeast(3),
                                effect: Box::new(delayed),
                                otherwise: None,
                            }
                        } else {
                            delayed
                        });
                        let ast = if mode == 2 {
                            crate::ability_spec::spell_effects(
                                vec![crate::ability_spec::one(
                                    crate::TargetSpecPredicate::PermanentTypes(vec![
                                        crate::PermanentType::Creature,
                                    ]),
                                )],
                                effects,
                                Some(duration.clone()),
                            )
                        } else {
                            ability(true, effects, duration.clone(), mode == 1)
                        };
                        let card = structured(ast).unwrap();
                        let (_, text) = rendered(card);
                        assert_eq!(text.contains("three or more times"), mode == 1, "{text}");
                        if mode == 1 && condition.is_some() && kind < 3 {
                            assert!(
                                text.contains("three or more times this turn, at the beginning"),
                                "{text}"
                            );
                        }
                        assert!(text.contains(boundary_text), "{text}");
                        assert_eq!(
                            text.contains("if it attacked this turn"),
                            condition == Some(EffectCondition::ObjectAttackedThisTurn),
                            "{text}"
                        );
                        assert_eq!(
                            text.contains("if it didn't attack this turn"),
                            condition == Some(EffectCondition::ObjectDidNotAttackThisTurn),
                            "{text}"
                        );
                        assert_eq!(text.contains("+X/+0"), kind == 1, "{text}");
                        assert_eq!(text.contains("flying and trample"), kind < 3, "{text}");
                    }
                }
            }
        }
    }
}

#[test]
fn captured_source_schedules_cross_payload_threshold_and_characteristic_parts() {
    for kind in [0, 2] {
        for duration in durations() {
            for (boundary, boundary_text) in boundaries() {
                for (payload, verb) in [
                    (
                        EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: crate::ScheduledPayload::CapturedObject {
                                subject: crate::EffectRecipient::Source,
                                action: crate::ScheduledObjectAction::Destroy { condition: None },
                            },
                        },
                        "destroy",
                    ),
                    (
                        EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: crate::ScheduledPayload::CapturedObject {
                                subject: crate::EffectRecipient::Source,
                                action: crate::ScheduledObjectAction::SacrificeByObjectController,
                            },
                        },
                        "sacrifice",
                    ),
                    (
                        EffectSpec::ScheduleEffect {
                            boundary,
                            unless_paid: None,
                            effect: crate::ScheduledPayload::CapturedObject {
                                subject: crate::EffectRecipient::Source,
                                action: crate::ScheduledObjectAction::Move(
                                    ZoneMoveDestination::OwnerHand,
                                ),
                            },
                        },
                        "return",
                    ),
                ] {
                    for tracked in [false, true] {
                        let mut effects = parts(kind, EffectRecipient::Source, &duration);
                        effects.push(if tracked {
                            EffectSpec::Conditional {
                                condition: EffectCondition::AbilityActivationsThisTurnAtLeast(3),
                                effect: Box::new(payload.clone()),
                                otherwise: None,
                            }
                        } else {
                            payload.clone()
                        });
                        let (_, text) = rendered(
                            structured(ability(false, effects, duration.clone(), tracked)).unwrap(),
                        );
                        assert!(text.to_lowercase().contains(verb), "{text}");
                        assert!(text.contains(boundary_text), "{text}");
                        assert!(text.contains("flying and trample"), "{text}");
                        assert_eq!(text.contains("three or more times"), tracked, "{text}");
                    }
                }
            }
        }
    }
}

#[test]
fn captured_zone_schedules_keep_source_target_and_snapshot_tags_separate() {
    for kind in 0..3 {
        for duration in durations() {
            for to_zone in [AbilityZone::Graveyard, AbilityZone::Exile] {
                for payload in [
                    EffectSpec::SacrificeBoundObject,
                    EffectSpec::DestroyObject {
                        recipient: EffectRecipient::Source,
                        regeneration_allowed: true,
                    },
                ] {
                    let mut effects = parts(kind, EffectRecipient::Target, &duration);
                    effects.push(EffectSpec::CreateDelayedZoneChangeTrigger {
                        event: crate::DelayedObjectEvent::ZoneChange {
                            from_zone: AbilityZone::Battlefield,
                            to_zone,
                        },
                        subject: EffectRecipient::Target,
                        effect: Box::new(payload),
                    });
                    let (catalog, text) = rendered(
                        structured(ability(true, effects, duration.clone(), false)).unwrap(),
                    );
                    assert!(text.contains("flying and trample"), "{text}");
                    assert_eq!(
                        text.contains("dies"),
                        to_zone == AbilityZone::Graveyard,
                        "{text}"
                    );
                    let primary = catalog
                        .abilities
                        .iter()
                        .find(|ability| ability.ordinal == 0)
                        .unwrap();
                    let program = catalog
                        .program(primary.programs.resolution.unwrap())
                        .unwrap();
                    assert_eq!(program.captures[0].kind, CaptureKind::SourceAtCreation);
                    assert_eq!(program.captures[1].kind, CaptureKind::LockedTarget);
                    if kind == 1 {
                        assert_eq!(
                            program
                                .captures
                                .iter()
                                .map(|capture| capture.tag)
                                .collect::<Vec<_>>(),
                            [0, 1, 2, 3]
                        );
                    }
                }
            }
        }
    }
    source_release_schedule_renders_the_source_trigger_and_target_payload();
}

fn source_release_schedule_renders_the_source_trigger_and_target_payload() {
    let effects = vec![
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
            effect: Box::new(EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed: false,
            }),
        },
    ];
    let (_, text) = rendered(
        structured(ability(
            true,
            effects,
            EffectDuration::UntilEndOfTurn,
            false,
        ))
        .unwrap(),
    );
    assert_eq!(
        text,
        "{1}: Target creature gains islandwalk until end of turn. When this creature leaves the battlefield this turn, destroy that creature. A creature destroyed this way can't be regenerated."
    );
}

#[test]
fn unsupported_captured_schedule_compositions_return_diagnostics() {
    let boundary = ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End);
    for mutation in 0..6 {
        let mut effects = parts(0, EffectRecipient::Source, &EffectDuration::UntilEndOfTurn);
        effects.push(EffectSpec::ScheduleEffect {
            boundary,
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::SacrificeByObjectController,
            },
        });
        match mutation {
            0 => effects.push(EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::Destroy { condition: None },
                },
            }),
            1 => {
                effects[0] = EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Flying,
                    recipient: EffectRecipient::Target,
                }
            }
            2 => {
                effects[0] = EffectSpec::PumpPowerByTargetPower {
                    recipient: EffectRecipient::Target,
                }
            }
            3 => effects.push(effects[0].clone()),
            4 => {
                effects[3] = EffectSpec::Conditional {
                    condition: EffectCondition::AbilityActivationsThisTurnAtLeast(3),
                    effect: Box::new(effects[3].clone()),
                    otherwise: None,
                }
            }
            5 => {
                effects[3] = EffectSpec::Conditional {
                    condition: EffectCondition::ObjectAttackedThisTurn,
                    effect: Box::new(effects[3].clone()),
                    otherwise: None,
                }
            }
            _ => unreachable!(),
        }
        let failure = structured(ability(
            false,
            effects,
            EffectDuration::UntilEndOfTurn,
            false,
        ))
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(
                    |diagnostic| diagnostic.reason == crate::UnsupportedReason::InvalidIr
                        && diagnostic.detail.contains("scheduling")
                ),
            "{mutation}: {failure:?}"
        );
    }
}

#[test]
fn delayed_zone_rendering_does_not_call_a_noncreature_move_death() {
    for permanent_types in [
        vec![crate::PermanentType::Artifact],
        vec![crate::PermanentType::Land],
        vec![
            crate::PermanentType::Artifact,
            crate::PermanentType::Creature,
        ],
    ] {
        let mut effects = parts(2, EffectRecipient::Target, &EffectDuration::UntilEndOfTurn);
        effects.push(EffectSpec::CreateDelayedZoneChangeTrigger {
            event: crate::DelayedObjectEvent::ZoneChange {
                from_zone: AbilityZone::Battlefield,
                to_zone: AbilityZone::Graveyard,
            },
            subject: EffectRecipient::Target,
            effect: Box::new(EffectSpec::SacrificeBoundObject),
        });
        let mut ast = ability(true, effects, EffectDuration::UntilEndOfTurn, false);
        let AbilityAst::ActivatedEffects { targets, .. } = &mut ast else {
            unreachable!();
        };
        targets[0].predicate = crate::TargetSpecPredicate::PermanentTypes(permanent_types);
        let (_, text) = rendered(structured(ast).unwrap());
        assert!(!text.contains("dies"), "{text}");
        assert!(text.contains("When that permanent is put into graveyard from battlefield this turn, sacrifice this creature."), "{text}");
    }
}

#[test]
fn captured_schedule_rendering_rejects_unrepresented_program_operands() {
    let mut effects = parts(1, EffectRecipient::Target, &EffectDuration::UntilEndOfTurn);
    effects.push(EffectSpec::ScheduleEffect {
        boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        unless_paid: None,
        effect: crate::ScheduledPayload::CapturedObject {
            subject: crate::EffectRecipient::Target,
            action: crate::ScheduledObjectAction::Destroy {
                condition: Some(EffectCondition::ObjectAttackedThisTurn),
            },
        },
    });
    let (original, _) = rendered(
        structured(ability(
            true,
            effects,
            EffectDuration::UntilEndOfTurn,
            false,
        ))
        .unwrap(),
    );
    let primary_id = original
        .abilities
        .iter()
        .find(|ability| ability.ordinal == 0)
        .unwrap()
        .id;
    let primary = original
        .ability(primary_id)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    let companion_id = original.linked_ability_pair(primary_id).unwrap();
    let companion = original
        .ability(companion_id)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    for mutation in 0..6 {
        let mut catalog = original.clone();
        let index = catalog
            .programs
            .iter()
            .position(|program| program == original.program(primary).unwrap())
            .unwrap();
        let linked_index = catalog
            .programs
            .iter()
            .position(|program| program == original.program(companion).unwrap())
            .unwrap();
        match mutation {
            0 => catalog.programs[index].captures[0].kind = CaptureKind::SourceAtCreation,
            1 => catalog.programs[index].operations.insert(
                1,
                Operation::ConstInt {
                    out: Register::new(40, ValueType::Int),
                    value: 99,
                },
            ),
            2 => catalog.programs[linked_index].operations.insert(
                0,
                Operation::ConstInt {
                    out: Register::new(40, ValueType::Int),
                    value: 99,
                },
            ),
            3 => {
                catalog
                    .abilities
                    .iter_mut()
                    .find(|ability| ability.id == companion_id)
                    .unwrap()
                    .trigger
                    .as_mut()
                    .unwrap()
                    .step = Some(TriggerStep::Draw);
            }
            4 => catalog.programs[index].captures[1].tag = 10,
            5 => {
                let contribution = original.ability(primary_id).unwrap().programs.continuous[0];
                let index = catalog
                    .programs
                    .iter()
                    .position(|program| program == original.program(contribution).unwrap())
                    .unwrap();
                catalog.programs[index].captures[0].tag = 9;
            }
            _ => unreachable!(),
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            !report.is_complete(),
            "mutation {mutation} silently rendered"
        );
    }
}

#[test]
fn captured_schedule_artifacts_preserve_source_blind_rendering() {
    let boundary = ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::Draw);
    for target in [false, true] {
        let recipient = if target {
            EffectRecipient::Target
        } else {
            EffectRecipient::Source
        };
        let mut effects = parts(
            u8::from(target),
            recipient,
            &EffectDuration::UntilEndOfCombat,
        );
        effects.push(if target {
            EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::Destroy {
                        condition: Some(EffectCondition::ObjectDidNotAttackThisTurn),
                    },
                },
            }
        } else {
            EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::Move(ZoneMoveDestination::OwnerHand),
                },
            }
        });
        let card = structured(ability(
            target,
            effects,
            EffectDuration::UntilEndOfCombat,
            false,
        ))
        .unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let promoted = crate::promote_cards(vec![card], &evidence).unwrap();
        let ruleset =
            crate::ruleset_for_cards(&crate::default_ruleset().unwrap(), &promoted.cards).unwrap();
        let catalog = crate::build_catalog(promoted.cards, &ruleset).unwrap();
        let text = render(&catalog);
        let manifest = crate::CardPackManifest {
            source_hash: crate::card_source_hash(b"typed schedule test"),
            compiler_hash: crate::compiler_hash(),
            evidence_hash: promoted.evidence_hash,
            ruleset_hash: ruleset.hash(),
            catalog_hash: catalog.canonical_hash(),
            registry_hash: catalog.registry_hash(),
            required_capabilities: catalog.required_capabilities(),
        };
        let artifact = crate::encode_cardpack(&crate::LoadedCardPack {
            catalog,
            ruleset,
            coverage: promoted.coverage,
            manifest,
            artifact_hash: vizier_core::Hash256::ZERO,
        })
        .unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        assert_eq!(render(&loaded.catalog), text);
    }
}
