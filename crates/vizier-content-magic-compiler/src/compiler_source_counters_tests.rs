use super::*;

fn has_native(program: &Program) -> bool {
    program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::NativeCall { .. }))
}

fn puts_entry_counters(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PutEntryCounters,
                ..
            }
        )
    })
}

fn counter_paid_source_prevention_preserves_the_oracle_subject() {
    let sources = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Healing Bear","layout":"normal","mana_cost":"{4}{W}","type_line":"Creature — Bear","oracle_text":"This creature enters with four healing counters on it.\nRemove a healing counter from this creature: Prevent the next 1 damage that would be dealt to this creature this turn.","power":"3","toughness":"3"}"#,
            "This creature enters with four healing counters on it.\nRemove a healing counter from this creature: Prevent the next 1 damage that would be dealt to this creature this turn.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Pronoun Bear","layout":"normal","mana_cost":"{4}{W}","type_line":"Creature — Bear","oracle_text":"This creature enters with four healing counters on it.\nRemove a healing counter from this creature: Prevent the next 1 damage that would be dealt to it this turn.","power":"3","toughness":"3"}"#,
            "This creature enters with four healing counters on it.\nRemove a healing counter from this creature: Prevent the next 1 damage that would be dealt to it this turn.",
        ),
    ];
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (source, expected) in sources {
        let card = crate::compile_json_line(source, &ruleset).expect("prevention compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), expected);
    }
}

fn assert_upkeep_counter_threshold_checks_the_post_change_count() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Generic Hunger Enchantment","layout":"normal","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, put a hunger counter on this enchantment. Then destroy this enchantment if it has five or more hunger counters on it."}"#;
    let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
        .expect("counter threshold trigger");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [
            EffectSpec::ChangeSourceCounters { .. },
            EffectSpec::Conditional { .. }
        ]
    ));
    let program = &ability.program;
    let propose = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            )
        })
        .expect("counter change proposal");
    let conditional = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::If {
                    then_operations,
                    ..
                } if matches!(then_operations.as_slice(), [Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    ..
                }])
            )
        })
        .expect("conditional destruction");
    let query = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectCounterCount,
                    ..
                }
            )
        })
        .expect("post-placement counter count");
    assert!(propose < query && query < conditional);
}

#[test]
fn variable_and_prevention_counter_clauses_compile_without_card_identity_dispatch() {
    crate::compiler_paradox::tests::paradox_clauses_compile_render_and_roundtrip_without_identity_dispatch();
    crate::compiler_radiance::tests::radiance_forms_roundtrip_and_refuse_mutants();
    crate::compiler_undergrowth::tests::counted_forms_compile_render_and_roundtrip_without_card_identity();
    crate::compiler_outlast::tests::costs_compile_render_and_round_trip();
    crate::compiler_outlast::tests::grants_use_shared_selection_and_the_same_activation();
    crate::compiler_afterlife::tests::assertions();
    crate::compiler_convert_adapt_tests::converted_adapt_uses_the_existing_actions_and_keeps_its_zero_counter_guard();
    crate::compiler_counter_mana_convert::tests::distributed_counter_mana_conversion_compiles_renders_and_round_trips();
    crate::compiler_adamant::tests::compiles_renders_and_roundtrips_payment_predicates();
    crate::compiler_converge::tests::compiles_generic_converge_forms_and_refuses_near_misses();
    crate::compiler_adapt::tests::assertions();
    crate::compiler_endure_tests::assertions();
    crate::compiler_fabricate_tests::fabricate_quantities_reminders_composition_and_catalog_roundtrip();
    crate::compiler_fabricate_tests::fabricate_refuses_invalid_numbers_and_decodes_exact_branches();
    crate::compiler_fabricate_tests::fabricate_renderer_refuses_changed_token_and_trigger_contracts(
    );
    crate::compiler_monstrosity::tests::assertions();
    crate::compiler_renown::tests::numbers_composition_reminders_and_catalog_roundtrip();
    crate::compiler_renown::tests::refuses_malformed_quantities_and_mislabelled_ir();
    counter_paid_source_prevention_preserves_the_oracle_subject();
    crate::compiler_variable_source_counter_tests::assert_variable_source_counter_mana_compiles_pays_and_renders();
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000179","name":"Generic Counter Hydra","layout":"normal","mana_cost":"{X}{R}{R}","type_line":"Creature — Hydra","oracle_text":"This creature enters with X +1/+1 counters on it.\nFor each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.\n{R}: Prevent the next 1 damage that would be dealt to this creature this turn.\n{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.","power":"0","toughness":"0"}"#;
    let compiled = crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
        .expect("source-counter clauses");
    assert!(matches!(
        compiled.abilities.as_slice(),
        [
            crate::compiler::CompiledAbility {
                ast: AbilityAst::StaticEffects { effects: entry_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::StaticEffects { effects: prevention_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::ActivatedEffects { effects: prevention, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::ActivatedEffects { effects: counters, .. },
                ..
            }
        ] if matches!(entry_effects.as_slice(), [
            EffectSpec::EntersWithVariableCounters {
                counter: CounterKind::PlusOnePlusOne,
            }
        ]) && matches!(prevention_effects.as_slice(), [
            EffectSpec::StaticCounterBackedSelfPrevention {
                counter: CounterKind::PlusOnePlusOne,
            }
        ]) && matches!(prevention.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: crate::DamagePreventionAmount::Next(crate::NumberExpr::Constant(1)),
            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Source),
            ..
        })]) && matches!(counters.as_slice(), [EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusOne,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }])
    ));
    assert!(
        compiled.abilities[3]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            ))
    );
    assert!(puts_entry_counters(&compiled.abilities[0].program));
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::EmitRestriction {
                        kind: RestrictionKind::CounterBackedSelfPrevention,
                        ..
                    }
                )
            })
    );
    assert!(!has_native(&compiled.abilities[1].program));
    assert!(!has_native(&compiled.abilities[0].program));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::EntersWithVariableCounters {
            counter: CounterKind::PlusOnePlusOne,
        })
    );
    assert!(!has_native(&compiled.abilities[3].program));
    crate::compiler_ice_tests::fylgja_activations_compile_with_healing_counters();
}

#[test]
fn fixed_and_bounded_counter_clauses_compile_without_card_identity_dispatch() {
    crate::compiler_triggers::spell_cast_counter::noncreature_tests::check_noncreature_oil();
    crate::compiler_triggers::spell_cast_counter::tests::subtype_cast_counter_compiles_without_card_identity();
    crate::compiler_vanishing_tests::vanishing_compiles_renders_roundtrips_and_rejects_mutants();
    assert_upkeep_counter_threshold_checks_the_post_change_count();
    let homarid = crate::compile_oracle_fixture(
        r#"{"oracle_id":"5d02b0d9-cc53-4967-84bb-8b7f5c489b5c","name":"Homarid","layout":"normal","mana_cost":"{2}{U}","type_line":"Creature — Homarid","oracle_text":"This creature enters with a tide counter on it.\nAt the beginning of your upkeep, put a tide counter on this creature.\nAs long as there is exactly one tide counter on this creature, it gets -1/-1.\nAs long as there are exactly three tide counters on this creature, it gets +1/+1.\nWhenever there are four or more tide counters on this creature, remove all tide counters from it.","power":"2","toughness":"2"}"#,
        &crate::default_ruleset().expect("Homarid ruleset"),
    )
    .expect("Homarid tide clauses");
    assert!(homarid.abilities.iter().any(|ability| {
        matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::EntersWithCounters {
                    counter: CounterKind::Tide,
                    count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(1)),
                }])
        )
    }));
    for count in [1, 3] {
        assert!(homarid.abilities.iter().any(|ability| {
            ability.spec.effects.iter().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::Conditional {
                        condition: crate::EffectCondition::SourceCounterCountExact {
                            counter: CounterKind::Tide,
                            count: found,
                        },
                        ..
                    } if *found == count
                )
            })
        }));
    }
    let clear = homarid
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "trigger.state_source_counter_clear")
        .expect("Homarid cleanup trigger");
    assert!(matches!(
        clear
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.observation_condition.as_ref()),
        Some(crate::TriggerObservationCondition::PermanentSet(
            crate::EffectCondition::SourceCounterCountAtLeast {
                counter: CounterKind::Tide,
                count: 4,
            }
        ))
    ));
    assert!(clear.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Clockwork Beast","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Beast","oracle_text":"This creature enters with seven +1/+0 counters on it.\nAt end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than seven. Activate only during your upkeep.","power":"0","toughness":"4"}"#;
    let compiled = crate::compile_oracle_fixture(
        source,
        &crate::default_ruleset().expect("Clockwork ruleset"),
    )
    .expect("Clockwork clauses");
    assert!(matches!(
        compiled.abilities.as_slice(),
        [
            crate::compiler::CompiledAbility {
                ast: AbilityAst::StaticEffects { effects: entry_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::TriggeredEffects { effects: counter_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::ActivatedEffects { effects, .. },
                ..
            }
        ] if matches!(entry_effects.as_slice(), [EffectSpec::EntersWithCounters {
            counter: CounterKind::PlusOnePlusZero,
            count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(7)),
        }]) && matches!(counter_effects.as_slice(), [EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusZero,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        }]) && matches!(effects.as_slice(), [EffectSpec::PutSourceCountersUpToActivationX {
            counter: CounterKind::PlusOnePlusZero,
            maximum: 7,
        }])
    ));
    assert!(puts_entry_counters(&compiled.abilities[0].program));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::EntersWithCounters {
            counter: CounterKind::PlusOnePlusZero,
            count: 7,
        })
    );
    assert!(
        compiled
            .abilities
            .iter()
            .all(|ability| !has_native(&ability.program))
    );
    assert!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectCounterCount,
                    ..
                }
            ))
    );
    assert_eq!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .filter(|operation| matches!(operation, Operation::CheckedSubtractFloorZero { .. }))
            .count(),
        3
    );

    assert_upkeep_combat_history_clause();
}

fn assert_upkeep_combat_history_clause() {
    let clock = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000017a","name":"Any Doom Clock","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a doom counter on this artifact.\nAt the beginning of your draw step, this artifact deals damage equal to the number of doom counters on it to each player.\n{4}: Remove a doom counter from this artifact. Any player may activate this ability but only during any upkeep step."}"#,
        &crate::default_ruleset().expect("doom counter ruleset"),
    )
    .expect("step counter and any-player activation clauses");
    assert_eq!(clock.abilities.len(), 3);
    assert!(
        clock.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::PlayersInTurnOrder,
                        ..
                    }
                )
            })
    );
    let activation = clock.abilities[2]
        .spec
        .activation
        .as_ref()
        .expect("counter-removal activation");
    assert_eq!(
        activation.timing,
        ActivationTiming::during_step(crate::TriggerStep::Upkeep, false)
    );
    assert_eq!(activation.authority, crate::ActivationAuthority::AnyPlayer);
    assert!(
        clock
            .abilities
            .iter()
            .all(|ability| !has_native(&ability.program))
    );

    let history_clause = "At the beginning of your upkeep, put a +1/+1 counter on this creature if it has blocked or been blocked since your last upkeep. Otherwise, remove a +1/+1 counter from it.";
    let history_source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000017a",
        "name": "Generic Counter Hunter",
        "layout": "normal",
        "type_line": "Creature — Beast",
        "oracle_text": format!(
            "This creature enters with six +1/+1 counters on it.\n{history_clause}"
        ),
        "power": "1",
        "toughness": "1"
    })
    .to_string();
    let history_compiled =
        crate::compile_oracle_fixture(&history_source, &crate::default_ruleset().expect("ruleset"))
            .expect("typed upkeep counter trigger");
    assert_eq!(history_compiled.abilities.len(), 2);
    let ability = &history_compiled.abilities[1];
    let trigger = ability.spec.trigger.as_ref().expect("upkeep trigger");
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectBlockedOrWasBlockedSinceLastUpkeep,
            effect,
            otherwise: Some(otherwise),
        }] if matches!(effect.as_ref(), EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusOne,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }) && matches!(otherwise.as_ref(), EffectSpec::ChangeSourceCounters {
            counter: CounterKind::PlusOnePlusOne,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        })
    ));

    assert_eq!(
        history_compiled.abilities[1].program.required_capabilities,
        std::collections::BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ])
    );
    assert!(
        history_compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                        ..
                    }
                )
            })
    );
}

#[test]
fn fading_round_trips_and_rejects_malformed_contracts() {
    crate::compiler_fading::tests::malformed_and_metadata_only_fading_are_refused();
    crate::compiler_fading::tests::numbered_fading_roundtrips_and_rejects_mutant_contracts();
}

#[test]
fn captured_damage_counter_clauses_compile_without_card_identity_dispatch() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Living Aura","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nWhenever you're dealt damage, put that many vitality counters on this Aura.\nAt the beginning of your upkeep, you may remove a vitality counter from this Aura. If you do, you gain 1 life."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("counter ruleset"))
            .expect("captured counter clauses");
    assert!(matches!(
        compiled.abilities.as_slice(),
        [
            crate::compiler::CompiledAbility {
                ast: AbilityAst::SpellEffects(_),
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::TriggeredEffects { effects: damage_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::TriggeredEffects { effects: upkeep_effects, .. },
                ..
            }
        ] if matches!(damage_effects.as_slice(), [
            EffectSpec::AddSourceCountersEqualToCapturedDamage {
                counter: CounterKind::Vitality,
            }
        ]) && matches!(upkeep_effects.as_slice(), [
            EffectSpec::TriggerPlayerChange { effect: crate::TriggerEffect::GainLife { player: crate::TriggerPlayer::AbilityController, amount: 1 } }
        ])
    ));
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            ))
    );
    assert!(!has_native(&compiled.abilities[1].program));
    assert!(
        compiled.abilities[2]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        ..
                    }
                )
            })
    );
    assert!(!has_native(&compiled.abilities[2].program));
}

#[test]
fn death_history_counter_clauses_compile_without_card_identity_dispatch() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Scavenging Creature","layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Zombie","oracle_text":"At the beginning of each end step, put a corpse counter on this creature for each creature that died this turn.\nRemove a corpse counter from this creature: Regenerate this creature.","power":"2","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("counter ruleset"))
            .expect("death-history counter clauses");
    assert!(matches!(
        compiled.abilities.as_slice(),
        [
            crate::compiler::CompiledAbility {
                ast: AbilityAst::TriggeredEffects { effects: trigger_effects, .. },
                ..
            },
            crate::compiler::CompiledAbility {
                ast: AbilityAst::ActivatedEffects { activation, effects, .. },
                ..
            }
        ] if matches!(trigger_effects.as_slice(), [
            EffectSpec::AddSourceCountersForCreaturesDiedThisTurn {
                counter: CounterKind::Corpse,
            }
        ]) && activation.source_counter_cost == Some(SourceCounterCostSpec {
            counter: CounterKind::Corpse,
            count: 1,
        }) && matches!(effects.as_slice(), [EffectSpec::Regenerate {
            recipient: EffectRecipient::Source,
            rider: None,
        }])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::CreaturesDiedThisTurn,
                    ..
                }
            ))
    );
    assert!(!has_native(&compiled.abilities[0].program));
}

#[test]
fn staged_counter_payment_compiles_preparation_cost_and_both_outcomes() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Wind Enchantment","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player."}"#;
    let compiled =
        crate::compile_json_line(source, &crate::default_ruleset().expect("counter ruleset"))
            .expect("staged counter payment");
    let [ability] = compiled.abilities.as_slice() else {
        panic!("one triggered ability");
    };
    let payment = ability
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("resolution payment");
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::PerSourceCounter {
            counter: CounterKind::Wind,
            ..
        }
    ));
    assert!(matches!(
        payment.preparation_effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: CounterKind::Wind,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }]
    ));
    assert_eq!(
        payment.alternate_effects,
        [EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice]
    );
    assert!(ability.payment_preparation_program.is_some());
    assert!(ability.payment_alternate_program.is_some());
    let usage = crate::MiddleTierUsage::from_card(&compiled);
    assert!(usage.effect_spec.contains("ChangeSourceCounters"));
    assert!(
        usage
            .effect_spec
            .contains("MoveSourceToOwnerGraveyardAsSacrifice")
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: SelectorKind::ObjectsInRegionByCardType,
            ..
        }
    )));
    assert!(!has_native(&ability.program));
    let life_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Any Life Cumulative Enchantment","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment","oracle_text":"Cumulative upkeep—Pay {B} and 1 life."}"#;
    let ruleset = crate::default_ruleset().expect("counter ruleset");
    let life =
        crate::compile_json_line(life_source, &ruleset).expect("cumulative upkeep with life");
    let life_payment = life.abilities[0]
        .spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.resolution_payment.as_ref())
        .expect("life payment");
    assert!(matches!(
        &life_payment.cost,
        crate::ResolutionPaymentCostSpec::PerSourceCounterAndLife {
            cost,
            counter: CounterKind::Age,
            life: 1,
        } if cost.symbols == [crate::ManaSymbol::Kind(crate::ManaKind::Black)]
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&life))
        .expect("linked cumulative life ruleset");
    let catalog =
        crate::build_catalog(vec![life], &linked).expect("cumulative life payment catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("cumulative life text"),
        "Cumulative upkeep—Pay {B} and 1 life."
    );
    crate::compiler_source_counters::cumulative_upkeep_counter::tests::generic_counter_upkeep_round_trips_and_renders();
    crate::compiler_ice_proofs::assert_mystic_might_aura();
    crate::compiler_ice_tests::time_bomb_compiler_assertions();
}
