use vizier_rules::{ActionKind, Operation, QueryKind};

use crate::{
    AbilityAst, ActivationTiming, CounterKind, DamagePreventionAmount, DamagePreventionRider,
    DamagePreventionSubject, DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec,
    EffectPrimitive, EffectRecipient, EffectSpec, GrantedKeyword, ManaColor, NumberExpr,
    TargetSpecPredicate, TriggerEventKind, TriggerSubject, compile_json_line, default_ruleset,
};

pub(crate) fn assert_assigned_ice_cards_reach_typed_compiler() {
    let sources = [
        r#"{"oracle_id":"40c3007a-be6c-4400-9139-12b9ca098ac4","name":"Shyft","layout":"normal","mana_cost":"{4}{U}","type_line":"Creature — Shapeshifter","oracle_text":"At the beginning of your upkeep, you may have this creature become the color or colors of your choice. (This effect lasts indefinitely.)","power":"4","toughness":"2","collector_number":"96"}"#,
        r#"{"oracle_id":"16d0aea2-4ca4-4a9d-8674-2863e085f514","name":"Chaos Lord","layout":"normal","mana_cost":"{4}{R}{R}{R}","type_line":"Creature — Human","oracle_text":"First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.","power":"7","toughness":"7","keywords":["First strike"]}"#,
        r#"{"oracle_id":"728e2960-1d85-4b3f-8b5b-915f9b9ffd2f","name":"Chaos Moon","layout":"normal","mana_cost":"{3}{R}","type_line":"Enchantment","oracle_text":"At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type."}"#,
        r#"{"oracle_id":"b6756608-a618-4e26-a090-ea8fc992def1","name":"Game of Chaos","layout":"normal","mana_cost":"{R}{R}{R}","type_line":"Sorcery","oracle_text":"Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.","keywords":["Double"]}"#,
    ];
    let ruleset = crate::default_ruleset().expect("ruleset");
    let cards = sources
        .iter()
        .map(|source| {
            crate::compile_oracle_fixture(source, &ruleset).expect("assigned ICE card compiles")
        })
        .collect::<Vec<_>>();
    let card_ruleset = crate::ruleset_for_cards(&ruleset, &cards).expect("assigned card ruleset");
    let catalog = crate::build_catalog(cards, &card_ruleset).expect("assigned card catalog");
    for (oracle_id, expected) in [
        (
            "40c3007a-be6c-4400-9139-12b9ca098ac4",
            "At the beginning of your upkeep, you may have this creature become the color or colors of your choice.",
        ),
        (
            "16d0aea2-4ca4-4a9d-8674-2863e085f514",
            "First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.",
        ),
        (
            "728e2960-1d85-4b3f-8b5b-915f9b9ffd2f",
            "At the beginning of each upkeep, count the number of permanents. If the number is odd, until end of turn, red creatures get +1/+1 and whenever a player taps a Mountain for mana, that player adds an additional {R}. If the number is even, until end of turn, red creatures get -1/-1 and if a player taps a Mountain for mana, that Mountain produces colorless mana instead of any other type.",
        ),
        (
            "b6756608-a618-4e26-a090-ea8fc992def1",
            "Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.",
        ),
    ] {
        let card_id = catalog
            .id_for_oracle(oracle_id)
            .expect("assigned card identity");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(card_id);
        assert!(report.is_complete(), "{oracle_id}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("assigned rules text"),
            expected,
            "{oracle_id}"
        );
    }
}

pub(crate) fn assert_snowman_combat_blocking_and_prevention_contracts() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000901",
        "name": "Generic Blocking Snowman",
        "layout": "normal",
        "mana_cost": "{3}{R}",
        "type_line": "Creature — Goblin",
        "oracle_text": "Whenever this creature blocks, prevent all combat damage that would be dealt to and dealt by it this turn.\n{T}: This creature deals 1 damage to target creature it's blocking.",
        "power": "1",
        "toughness": "1",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("blocking prevention card");
    let trigger = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "damage.prevention.combat_to_and_by_source")
        .expect("blocking prevention trigger");
    assert_eq!(
        trigger.spec.trigger.as_ref().expect("trigger").event,
        TriggerEventKind::BecomesBlocking
    );
    assert_eq!(
        trigger.spec.trigger.as_ref().expect("trigger").subject,
        TriggerSubject::Source
    );
    assert!(matches!(
        trigger.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::ToAndBy(EffectRecipient::Source),
                source: DamageSourceSpec::Any,
                kind: crate::PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            }
        )]
    ));
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
    // A mandatory prevention never reaches the optional action, whose sole
    // reader opens the may-resolution choice.
    assert!(!trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::MayCreateObjectCombatDamagePrevention,
            ..
        }
    )));
    assert_optional_combat_damage_prevention_takes_the_may_action();

    let activated = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(1),
                    recipient: EffectRecipient::Target,
                })]
            )
        })
        .expect("blocking damage activation");
    assert_eq!(
        activated.spec.targets[0].predicate,
        TargetSpecPredicate::CreatureBlockedBySource
    );
}

pub(crate) fn assert_royal_guard_unblocked_redirection_lowers_to_runtime_replacement() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000902",
        "name": "Generic Royal Guard",
        "layout": "normal",
        "mana_cost": "{3}{W}{W}",
        "type_line": "Creature — Human Soldier",
        "oracle_text": "{T}: All combat damage that would be dealt to you by unblocked creatures this turn is dealt to this creature instead.",
        "power": "2",
        "toughness": "5",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("unblocked redirection card");
    let ability = &card.abilities[0];
    assert!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .taps_source
    );
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ReplaceDamage {
                amount: DamageReplacementAmount::All,
                recipient: EffectRecipient::AbilityController,
                source: DamageSourceSpec::UnblockedCombatCreatures,
                outcome: DamageReplacementOutcome::RedirectToSource,
            }
        )]
    ));
    assert!(matches!(
        crate::decode_created_replacement(&ability.program),
        Some(crate::CreatedReplacement::UnblockedCombatDamageToSource)
    ));
}

pub(crate) fn assert_pit_trap_destroy_contract_keeps_attacking_flying_exclusions_and_no_regeneration()
 {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000903",
        "name": "Generic Pit Trap",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": "Artifact",
        "oracle_text": "{2}, {T}, Sacrifice this artifact: Destroy target attacking creature without flying. It can't be regenerated.",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("destroy trap card");
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed: false,
        }]
    ));
    assert!(matches!(
        &ability.spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            excluded_keywords,
            attacking: Some(true),
            ..
        } if required_types == &[crate::PermanentType::Creature]
            && excluded_keywords == &[GrantedKeyword::Flying]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            ..
        }
    )));
}

pub(crate) fn assert_norritt_blue_untap_and_any_turn_attack_requirement_compile_typed_windows() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000904",
        "name": "Generic Imp Controller",
        "layout": "normal",
        "mana_cost": "{3}{B}",
        "type_line": "Creature — Imp",
        "oracle_text": "{T}: Untap target blue creature.\n{T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That creature attacks this turn if able. Destroy it at the beginning of the next end step if it didn't attack this turn. Activate only before attackers are declared.",
        "power": "1",
        "toughness": "1",
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("typed attack requirement card");

    let untap = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::Target,
                }]
            )
        })
        .expect("blue untap ability");
    assert!(matches!(
        &untap.spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_colors,
            ..
        } if required_types == &[crate::PermanentType::Creature]
            && required_colors == &[ManaColor::Blue]
    ));

    let attack =
        card.abilities
            .iter()
            .find(|ability| {
                ability.spec.activation.as_ref().is_some_and(|activation| {
                    activation.timing == ActivationTiming::BeforeAttackers
                })
            })
            .expect("before-attackers attack ability");
    assert!(matches!(
        attack.spec.targets[0].predicate,
        TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(ref subtype)
            if subtype == "Wall"
    ));
    assert!(matches!(
        attack.spec.effects.as_slice(),
        [
            EffectSpec::CreateRuleEffect { .. },
            EffectSpec::ScheduleEffect {
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::Destroy { .. },
                },
                ..
            }
        ]
    ));
}

fn source(name: &str, oracle_text: &str, type_line: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000301",
        "name": name,
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": type_line,
        "oracle_text": oracle_text,
    })
    .to_string()
}

fn assert_rules_text(card: crate::CompiledCard, expected: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("rules text"), expected);
}

fn assert_ice_oracle_clauses_lower_to_shared_typed_effects() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let foxfire = crate::compile_oracle_fixture(
        &source(
            "Foxfire",
            "Untap target attacking creature. Prevent all combat damage that would be dealt to and dealt by that creature this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Foxfire");
    assert!(matches!(
        &foxfire.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(
                &spell.targets[0].predicate,
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types,
                    attacking: Some(true),
                    ..
                } if required_types == &[crate::PermanentType::Creature]
            )
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::SetTapped {
                            tapped: false,
                            recipient: EffectRecipient::Target,
                        },
                        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                            amount: crate::DamagePreventionAmount::All,
                            subject: crate::DamagePreventionSubject::ToAndBy(EffectRecipient::Target),
                            source: crate::DamageSourceSpec::Any,
                            kind: crate::PreventedDamageKind::Combat,
                            rider: crate::DamagePreventionRider::None,
                        }),
                        EffectSpec::ScheduleEffect {
                            unless_paid: None,
                            boundary: vizier_rules::ScheduleBoundaryKind {
                                step: vizier_rules::ScheduleStep::Upkeep,
                                player: None,
                            },
                            effect: crate::ScheduledPayload::Resolve(effect),
                        }
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
                        recipient: EffectRecipient::AbilityController,
                        count: NumberExpr::Constant(1),
                    }))
                )
    ));
    assert_eq!(foxfire.abilities.len(), 2);

    let heal = crate::compile_oracle_fixture(
        &source(
            "Heal",
            "Prevent the next 1 damage that would be dealt to any target this turn.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Heal");
    assert!(matches!(
        &heal.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate == TargetSpecPredicate::Any
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                            amount: crate::DamagePreventionAmount::Next(NumberExpr::Constant(1)),
                            subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Target),
                            source: crate::DamageSourceSpec::Any,
                            kind: crate::PreventedDamageKind::Any,
                            rider: crate::DamagePreventionRider::None,
                        }),
                        EffectSpec::ScheduleEffect {
                            unless_paid: None,
                            boundary: vizier_rules::ScheduleBoundaryKind {
                                step: vizier_rules::ScheduleStep::Upkeep,
                                player: None,
                            },
                            effect: crate::ScheduledPayload::Resolve(effect),
                        }
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
                        recipient: EffectRecipient::AbilityController,
                        count: NumberExpr::Constant(1),
                    }))
                )
    ));

    let touch = crate::compile_oracle_fixture(
        &source(
            "Touch of Death",
            "Touch of Death deals 1 damage to target player or planeswalker. You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("Touch of Death");
    assert!(matches!(
        &touch.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate == TargetSpecPredicate::PlayerOrPlaneswalker
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::Primitive(EffectPrimitive::DealDamage { kind: (),
                            amount: NumberExpr::Constant(1),
                            recipient: EffectRecipient::Target,
                        }),
                        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                            amount: NumberExpr::Constant(1),
                            recipient: EffectRecipient::AbilityController,
                        }),
                        EffectSpec::ScheduleEffect {
                            unless_paid: None,
                            boundary: vizier_rules::ScheduleBoundaryKind {
                                step: vizier_rules::ScheduleStep::Upkeep,
                                player: None,
                            },
                            effect: crate::ScheduledPayload::Resolve(effect),
                        }
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
                        recipient: EffectRecipient::AbilityController,
                        count: NumberExpr::Constant(1),
                    }))
                )
    ));
    let touch_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&touch))
        .expect("Touch of Death linked rules");
    let touch_catalog = crate::build_catalog(vec![touch], &touch_rules).expect("Touch catalog");
    let touch_report = crate::RulesTextRenderer::new(&touch_catalog, crate::ReminderPolicy::None)
        .render_card(touch_catalog.cards[0].id);
    assert!(touch_report.is_complete(), "{:?}", touch_report.errors);
    assert_eq!(
        touch_report
            .plain_text(&touch_catalog)
            .expect("Touch rules text"),
        "Touch of Death deals 1 damage to target player or planeswalker. You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep."
    );

    let mind_ravel = crate::compile_oracle_fixture(
        &source(
            "Mind Ravel",
            "Target player discards a card.\nDraw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("Mind Ravel");
    assert!(matches!(
        &mind_ravel.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate == TargetSpecPredicate::Player
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard { .. }),
                        EffectSpec::ScheduleEffect {
                            unless_paid: None,
                            boundary: vizier_rules::ScheduleBoundaryKind {
                                step: vizier_rules::ScheduleStep::Upkeep,
                                player: None,
                            },
                            effect: crate::ScheduledPayload::Resolve(effect),
                        }
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
                        recipient: EffectRecipient::AbilityController,
                        count: NumberExpr::Constant(1),
                    }))
                )
    ));
    let mind_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&mind_ravel))
        .expect("Mind Ravel linked rules");
    let mind_catalog = crate::build_catalog(vec![mind_ravel], &mind_rules).expect("Mind catalog");
    let mind_report = crate::RulesTextRenderer::new(&mind_catalog, crate::ReminderPolicy::None)
        .render_card(mind_catalog.cards[0].id);
    assert!(mind_report.is_complete(), "{:?}", mind_report.errors);
    assert_eq!(
        mind_report
            .plain_text(&mind_catalog)
            .expect("Mind Ravel rules text"),
        "Target player discards a card.\nDraw a card at the beginning of the next turn's upkeep."
    );
}

fn assert_delayed_draw_renders_with_the_next_turn_upkeep_wording() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Delayed Draw",
            "Draw a card at the beginning of the next turn's upkeep.",
            "Sorcery",
        ),
        &ruleset,
    )
    .expect("delayed draw");
    let linked_rules =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Draw a card at the beginning of the next turn's upkeep."
    );

    let clairvoyance = crate::compile_oracle_fixture(
        &source(
            "Clairvoyance",
            "Look at target player's hand.\nDraw a card at the beginning of the next turn's upkeep.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Clairvoyance");
    assert!(matches!(
        clairvoyance.abilities[0].spec.effects.as_slice(),
        [
            EffectSpec::Inspect(crate::InspectionSubject::TargetHand { random_card: false }),
            EffectSpec::ScheduleEffect { effect: crate::ScheduledPayload::Resolve(effect), .. }
        ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
            recipient: EffectRecipient::AbilityController,
            count: NumberExpr::Constant(1),
        }))
    ));
    assert_eq!(clairvoyance.abilities.len(), 2);
    let linked_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&clairvoyance))
        .expect("linked rules");
    let catalog = crate::build_catalog(vec![clairvoyance], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Look at target player's hand.\nDraw a card at the beginning of the next turn's upkeep."
    );
}

fn assert_targeted_banding_spell_composes_with_delayed_draw() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle = "Target creature gains banding until end of turn. (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding a player controls are blocking or being blocked by a creature, that player divides that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nDraw a card at the beginning of the next turn's upkeep.";
    let rendered_oracle = "Target creature gains banding until end of turn.\nDraw a card at the beginning of the next turn's upkeep.";
    let card = crate::compile_oracle_fixture(&source("Formation", oracle, "Instant"), &ruleset)
        .expect("Formation");
    assert!(matches!(
        &card.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate == TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
                && matches!(
                    spell.effects.as_slice(),
                    [
                        EffectSpec::GrantKeyword {
                            keyword: GrantedKeyword::Banding,
                            recipient: EffectRecipient::Target,
                        },
                        EffectSpec::ScheduleEffect {
                            unless_paid: None,
                            boundary: vizier_rules::ScheduleBoundaryKind {
                                step: vizier_rules::ScheduleStep::Upkeep,
                                player: None,
                            },
                            effect: crate::ScheduledPayload::Resolve(effect),
                        }
                    ] if matches!(effect.as_ref(), EffectSpec::Primitive(EffectPrimitive::Draw {
                        recipient: EffectRecipient::AbilityController,
                        count: NumberExpr::Constant(1),
                    }))
                )
    ));
    let linked_rules =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked_rules).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        rendered_oracle
    );
}

pub(crate) fn assert_ice_behavior_support() {
    assert_assigned_ice_cards_reach_typed_compiler();
    assert_ice_oracle_clauses_lower_to_shared_typed_effects();
    crate::compiler_ice_snow_tests::assert_ice_snow_landwalk_and_snow_condition_lower_to_typed_ir();
    assert_delayed_draw_renders_with_the_next_turn_upkeep_wording();
    assert_assigned_ice_cards_compile_and_render_their_oracle_text();
    assert_vertigo_compiles_damage_and_targeted_keyword_removal();
    assert_ghostly_flame_compiles_a_damage_source_color_override();
    assert_sacred_boon_compiles_a_prevention_rider_and_end_step_companion();
    assert_conditional_modal_blasts_share_the_typed_target_contract();
    assert_ice_trigger_clauses_round_trip_through_rules_text();
    spell_cast_may_pay_untap_compiles_for_colored_spells();
    combat_power_attack_restriction_compiles_and_renders();
    battle_cry_compiles_to_untap_and_delayed_block_pump();
}

/// The colored-source damage and attack-wide destruction triggers rebuild
/// their exact Oracle sentences from their typed operands.
fn assert_ice_trigger_clauses_round_trip_through_rules_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, type_line, oracle_text) in [
        (
            "Generic Damage Ward",
            "Enchantment",
            "Whenever a red creature or spell deals damage, this enchantment deals that much damage to that creature's or spell's controller.",
        ),
        (
            "Generic Attack Purge",
            "Enchantment",
            "Whenever a player attacks with one or more creatures, destroy all untapped non-Wall creatures that player controls that didn't attack, except for creatures the player hasn't controlled continuously since the beginning of the turn.",
        ),
    ] {
        let card = crate::compile_oracle_fixture(&source(name, oracle_text, type_line), &ruleset)
            .expect("ICE trigger clause");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("trigger rules");
        let catalog = crate::build_catalog(vec![card], &linked).expect("trigger catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("trigger rules text"),
            oracle_text
        );
    }
}

fn assert_conditional_modal_blasts_share_the_typed_target_contract() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (color, name, expected) in [
        ("red", "Hydroblast", crate::ManaColor::Red),
        ("blue", "Pyroblast", crate::ManaColor::Blue),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-000000000239","name":"{name}","layout":"normal","mana_cost":"{{U}}","type_line":"Instant","oracle_text":"Choose one —\n• Counter target spell if it's {color}.\n• Destroy target permanent if it's {color}."}}"#
        );
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("conditional modal blast");
        assert!(matches!(
            compiled.abilities[0].spec.targets[0].predicate,
            crate::TargetSpecPredicate::SpellOrPermanentColorConditional(actual)
                if actual == expected
        ));
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [crate::EffectSpec::CounterOrDestroyTarget]
        ));
        // The color guards the resolution, so both actions sit behind a
        // color query instead of narrowing the target itself.
        let [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstInt { value, .. },
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::TargetHasColors,
                ..
            },
            vizier_rules::Operation::If {
                then_operations,
                else_operations,
                ..
            },
            vizier_rules::Operation::Return,
        ] = compiled.abilities[0].program.operations.as_slice()
        else {
            panic!("expected a color-guarded counter-or-destroy program");
        };
        assert_eq!(*value, i64::from(expected.runtime_bit()));
        assert_eq!(then_operations.len(), 3);
        assert!(else_operations.is_empty());
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("blast rules");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("blast catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("blast rules text"),
            format!(
                "Choose one —\n• Counter target spell if it's {color}.\n• Destroy target permanent if it's {color}."
            )
        );
    }
}

fn spell_cast_may_pay_untap_compiles_for_colored_spells() {
    let ruleset = default_ruleset().expect("ruleset");
    for (name, color_name, color) in [
        ("Generic White Talisman", "white", ManaColor::White),
        ("Generic Black Talisman", "black", ManaColor::Black),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-0000-0000-000000000999",
            "name": name,
            "layout": "normal",
            "mana_cost": "{2}",
            "type_line": "Artifact",
            "oracle_text": format!(
                "Whenever a player casts a {color_name} spell, you may pay {{3}}. If you do, untap target permanent."
            ),
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect(name);
        let [ability] = card.abilities.as_slice() else {
            panic!("spell-cast trigger")
        };
        let trigger = ability.spec.trigger.as_ref().expect("trigger spec");
        assert_eq!(trigger.event, TriggerEventKind::SpellCast);
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(
            trigger.object_filter,
            Some(TargetSpecPredicate::SpellColor(color))
        );
        assert!(matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects {
                targets,
                effects,
                ..
            } if matches!(targets.as_slice(), [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Permanent,
                ..
            }])
                && matches!(effects.as_slice(), [EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::Target,
                }])
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                ..
            }
        )));
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            format!(
                "Whenever a player casts a {color_name} spell, you may pay {{3}}. If you do, untap target permanent."
            )
        );
    }
}

fn combat_power_attack_restriction_compiles_and_renders() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000998",
        "name": "Generic Power Restricted Mutant",
        "layout": "normal",
        "mana_cost": "{2}{R}{R}",
        "type_line": "Creature — Goblin Mutant",
        "oracle_text": "Trample\nThis creature can't attack if defending player controls an untapped creature with power 3 or greater.\nThis creature can't block creatures with power 3 or greater.",
        "power": "5",
        "toughness": "3",
        "keywords": ["Trample"],
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("power-restricted mutant");
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(3)]
    )));
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticBlockPowerRestriction(
            crate::BlockPowerRestriction::MinimumPower(3)
        )]
    )));
    let attack = card
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(3)]
            )
        })
        .expect("attack restriction");
    assert!(attack.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitRestriction {
            kind: vizier_rules::RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast,
            ..
        }
    )));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Trample\nThis creature can't attack if defending player controls an untapped creature with power 3 or greater.\nThis creature can't block creatures with power 3 or greater."
    );
}

fn battle_cry_compiles_to_untap_and_delayed_block_pump() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000997",
        "name": "Generic Battle Cry",
        "layout": "normal",
        "mana_cost": "{2}{W}",
        "type_line": "Instant",
        "oracle_text": "Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn."
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("Battle Cry");
    let delayed = card
        .abilities
        .iter()
        .find(|ability| {
            ability.mechanic_id == "trigger.delayed_combat_block_pump"
                && ability
                    .link
                    .is_some_and(|link| link.role == crate::AbilityLinkRole::LinkedReference)
        })
        .expect("composed spell ability");
    assert!(matches!(
        delayed.spec.effects.as_slice(),
        [
            EffectSpec::SetChosenObjectsTapped {
                tapped: Some(false),
                selector: Some(selector),
                ..
            },
            EffectSpec::DelayedTrigger {
                event: TriggerEventKind::BecomesBlocking,
                effect,
            },
        ] if selector.region == vizier_rules::RegionKind::Battlefield
            && selector.controller == Some(EffectRecipient::AbilityController)
            && selector.color == Some(crate::PermanentSetColor::Constant(ManaColor::White))
            && matches!(effect.as_ref(), EffectSpec::Pump {
                power: NumberExpr::Constant(0),
                toughness: NumberExpr::Constant(1),
                recipient: EffectRecipient::Source,
            })
    ));
    assert!(!delayed.continuous_programs.is_empty());
    assert_eq!(
        card.abilities
            .iter()
            .filter(|ability| ability.spec.kind == crate::AbilityKind::Spell)
            .count(),
        1,
        "both Oracle clauses resolve through one spell ability"
    );
    assert!(card.abilities.iter().any(|ability| {
        ability
            .link
            .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
            && ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::BecomesBlocking)
            && ability.continuous_programs.is_empty()
    }));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("Battle Cry linked rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Battle Cry catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Battle Cry rules text"),
        "Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn."
    );
    trailblazer_compiles_as_a_targeted_temporary_blocking_prohibition();
    johtull_wurm_compiles_as_a_signed_blocked_count_pump();
    essence_flare_compiles_its_attached_pump_and_minus_zero_minus_one_trigger();
    stone_spirit_compiles_flying_as_a_typed_blocker_restriction();
}

fn trailblazer_compiles_as_a_targeted_temporary_blocking_prohibition() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Trailblazer",
            "Target creature can't be blocked this turn.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("target creature cannot be blocked");
    let ability = &card.abilities[0];
    assert!(matches!(
        &ability.ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.targets.as_slice(), [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::PermanentTypes(types),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }] if types == &[crate::PermanentType::Creature])
                && spell.effects.as_slice() == [EffectSpec::CantBeBlockedUntilEndOfTurn { recipient: crate::EffectRecipient::Target }]
                && spell.duration == Some(crate::EffectDuration::UntilEndOfTurn)
    ));
    assert_eq!(
        ability.mechanic_id,
        "combat.cant_be_blocked_until_end_of_turn"
    );
    assert_rules_text(card, "Target creature can't be blocked this turn.");
}

fn johtull_wurm_compiles_as_a_signed_blocked_count_pump() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Wurm",
            "Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.",
            "Creature — Wurm",
        ),
        &ruleset,
    )
    .expect("blocked-count trigger");
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "combat.blocked_count_pump")
        .expect("blocked-count ability");
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::CombatCountPowerToughness {
            power: crate::NumberExpr::Constant(-2),
            toughness: crate::NumberExpr::Constant(-1),
            count: crate::CombatCountSpec::BlockersBeyondFirst,
            recipient: EffectRecipient::Source,
        }]
    ));
    assert_eq!(
        ability.spec.trigger.as_ref().expect("trigger").event,
        TriggerEventKind::BecomesBlocked
    );
    assert_eq!(
        ability.spec.duration,
        Some(crate::EffectDuration::UntilEndOfTurn)
    );
    assert_rules_text(
        card,
        "Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.",
    );
}

fn essence_flare_compiles_its_attached_pump_and_minus_zero_minus_one_trigger() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Essence Flare",
            "Enchant creature\nEnchanted creature gets +2/+0.\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.",
            "Enchantment — Aura",
        ),
        &ruleset,
    )
    .expect("Essence Flare");
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticPowerToughness {
            power: 2,
            toughness: 0,
            selector,
            keyword: None,
        }] if selector.object_relation == crate::StaticObjectRelation::AttachedToSource
    )));
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::MinusZeroMinusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::AttachedObject,
            }
        )]
    )));
    assert_rules_text(
        card,
        "Enchant creature\nEnchanted creature gets +2/+0.\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.",
    );
}

fn stone_spirit_compiles_flying_as_a_typed_blocker_restriction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Generic Stone Spirit",
            "This creature can't be blocked by creatures with flying.",
            "Creature — Spirit",
        ),
        &ruleset,
    )
    .expect("Stone Spirit");
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::StaticCantBeBlockedByPermanentTypes {
            restriction: crate::BlockerRestrictionSpec::Keyword(GrantedKeyword::Flying),
        }]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::EmitRestriction {
            kind: vizier_rules::RestrictionKind::CantBeBlockedByKeyword,
            ..
        }
    )));
    assert_rules_text(
        card,
        "This creature can't be blocked by creatures with flying.",
    );

    let reach = crate::compile_oracle_fixture(
        &source(
            "Generic Reach Evasion",
            "This creature can't be blocked by creatures with reach.",
            "Creature — Spirit",
        ),
        &ruleset,
    )
    .expect("generic blocker keyword restriction");
    assert!(matches!(
        reach.abilities[0].spec.effects.as_slice(),
        [EffectSpec::StaticCantBeBlockedByPermanentTypes {
            restriction: crate::BlockerRestrictionSpec::Keyword(GrantedKeyword::Reach),
        }]
    ));
}

#[test]
fn delayed_draw_composition_preserves_numeric_damage_and_rejects_unbound_payment() {
    crate::compiler_delayed_draw_tests::assigned_ice_spells_share_capture_free_delayed_draw_lowering();
    assert_targeted_banding_spell_composes_with_delayed_draw();
    crate::compiler_ice_delayed_draw_tests::assert_infuse_compiles_typed_target_untap_and_delayed_draw();
    crate::compiler_ice_delayed_draw_tests::assert_ray_of_erasure_compiles_mill_and_delayed_draw();
    let ruleset = crate::default_ruleset().unwrap();
    let oracle = "Generic Flare deals 1 damage to any target.\nDraw a card at the beginning of the next turn's upkeep.";
    let card = crate::compile_oracle_fixture(&source("Generic Flare", oracle, "Instant"), &ruleset)
        .unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
    let payment = source(
        "Generic Delayed Counter",
        "Counter target spell unless its controller pays {1}.\nDraw a card at the beginning of the next turn's upkeep.",
        "Instant",
    );
    assert!(crate::compile_oracle_fixture(&payment, &ruleset).is_ok());

    let mut malformed = catalog.clone();
    let primary = malformed
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Spell)
        .unwrap();
    let program = primary.programs.resolution.unwrap();
    let operations = &mut malformed.programs[program.index() as usize].operations;
    if let Some(vizier_rules::Operation::ApplyAction { inputs, .. }) =
        operations.iter_mut().find(|op| {
            matches!(
                op,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ScheduleProgram,
                    ..
                }
            )
        })
    {
        inputs.pop();
    } else {
        panic!("schedule action");
    }
    assert!(
        !crate::RulesTextRenderer::new(&malformed, crate::ReminderPolicy::None)
            .render_card(malformed.cards[0].id)
            .is_complete()
    );

    scarabs::ice_scarabs_compile_color_blocking_and_opponent_conditions();
    scarabs::spectral_shield_composes_characteristics_and_spell_targeting();
}

#[path = "compiler_ice_tests/scarabs.rs"]
mod scarabs;

#[path = "compiler_ice_sacrifice_tests.rs"]
mod sacrifice;
pub(crate) use sacrifice::{
    freyalise_supplicant_compiler_assertions, gangrenous_zombies_compiler_assertions,
    goblin_lyre_compiler_assertions, hecatomb_compiler_assertions, sunstone_compiler_assertions,
    time_bomb_compiler_assertions,
};

#[path = "compiler_ice_choice_tests.rs"]
mod choices;
pub(crate) use choices::{
    ice_chromatic_armor_reaches_typed_counter_and_color_compiler,
    ice_elvish_healer_reaches_typed_conditional_prevention_compiler,
    ice_vexing_arcanix_reaches_typed_card_name_compiler,
};

pub(super) fn bone_shaman_activation_compiles_as_a_typed_rule_effect() {
    let ruleset = default_ruleset().expect("ruleset");
    let bone = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Bone Shaman","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Human Shaman","oracle_text":"{B}: Until end of turn, this creature gains \"Creatures dealt damage by this creature this turn can't be regenerated this turn.\"","power":"1","toughness":"1"}"#,
        &ruleset,
    )
    .expect("Bone Shaman");
    assert!(matches!(
        bone.abilities[0].spec.effects.as_slice(),
        [EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::CantRegenerateDamagedBySource,
            recipient: EffectRecipient::Source,
            duration: crate::EffectDuration::UntilEndOfTurn,
        }]
    ));
    assert!(
        bone.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                }
            ))
    );
}

pub(super) fn fylgja_activations_compile_with_healing_counters() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Fylgja","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nThis Aura enters with four healing counters on it.\nRemove a healing counter from this Aura: Prevent the next 1 damage that would be dealt to enchanted creature this turn.\n{2}{W}: Put a healing counter on this Aura."}"#;
    let compiled =
        compile_json_line(source, &default_ruleset().expect("ruleset")).expect("Fylgja clauses");
    assert!(compiled.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::EntersWithCounters {
            counter: CounterKind::Healing,
            count: crate::EntryCounterAmount::Expression(crate::NumberExpr::Constant(4)),
        }]
    )));
    assert!(compiled.abilities.iter().any(|ability| {
        matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::PreventDamage {
                    subject: crate::DamagePreventionSubject::Recipient(
                        EffectRecipient::AttachedObject
                    ),
                    amount: crate::DamagePreventionAmount::Next(NumberExpr::Constant(1)),
                    ..
                }
            )]
        ) && ability.spec.activation.as_ref().is_some_and(|activation| {
            activation.source_counter_cost
                == Some(crate::SourceCounterCostSpec {
                    counter: CounterKind::Healing,
                    count: 1,
                })
        })
    }));
    assert!(compiled.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::ChangeSourceCounters {
            counter: CounterKind::Healing,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }]
    )));
}

pub(super) fn karplusan_yeti_activation_compiles_as_power_exchange() {
    let ruleset = default_ruleset().expect("ruleset");
    let yeti = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Karplusan Yeti","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Yeti","oracle_text":"{T}: This creature deals damage equal to its power to target creature. That creature deals damage equal to its power to this creature.","power":"3","toughness":"3"}"#,
        &ruleset,
    )
    .expect("Karplusan Yeti");
    assert!(matches!(
        yeti.abilities[0].spec.effects.as_slice(),
        [
            EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(crate::NumberVariable::Star),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(crate::NumberVariable::Star),
                recipient: EffectRecipient::Source,
            }),
        ]
    ));
    assert_eq!(
        yeti.abilities[0]
            .program
            .operations
            .iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::Query {
                        kind: QueryKind::ObjectPower | QueryKind::TargetPower,
                        ..
                    }
                )
            })
            .count(),
        2
    );
}

pub(super) fn adarkar_wastes_activation_compiles_with_controller_damage() {
    let ruleset = default_ruleset().expect("ruleset");
    let wastes = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Adarkar Wastes","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {W} or {U}. This land deals 1 damage to you."}"#,
        &ruleset,
    )
    .expect("Adarkar Wastes");
    assert!(wastes.abilities.iter().any(|ability| {
        ability
            .spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.mana_ability)
            && matches!(
                ability.spec.effects.as_slice(),
                [
                    crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { choices, .. }),
                    EffectSpec::Primitive(EffectPrimitive::DealDamage { kind: (),
                        amount: NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    })
                ] if choices == &[
                    vec![crate::ManaColor::White],
                    vec![crate::ManaColor::Blue],
                ]
            )
    }));
}

/// The Oracle "you may have it assign no combat damage this turn" reaches the
/// optional action, which is what asks its controller; the mandatory
/// prevention above keeps the plain action and resolves without a choice.
fn assert_optional_combat_damage_prevention_takes_the_may_action() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000902",
        "name": "Generic Optional Cloak",
        "layout": "normal",
        "mana_cost": "{1}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature you control\nWhenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.",
        "keywords": ["Enchant"],
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
        .expect("optional prevention card");
    let trigger = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "trigger.attacker_unblocked_optional_damage")
        .expect("optional prevention trigger");
    assert!(trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            ..
        }
    )));
    assert!(!trigger.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::CreateObjectCombatDamagePrevention,
            ..
        }
    )));
}

fn assert_assigned_ice_cards_compile_and_render_their_oracle_text() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (name, mana_cost, type_line, oracle_text) in [
        (
            "Lava Burst",
            "{X}{R}",
            "Sorcery",
            "Lava Burst deals X damage to any target. If Lava Burst would deal damage to a creature, that damage can't be prevented or dealt instead to another permanent or player.",
        ),
        (
            "Seizures",
            "{1}{B}",
            "Enchantment — Aura",
            "Enchant creature\nWhenever enchanted creature becomes tapped, this Aura deals 3 damage to that creature's controller unless that player pays {3}.",
        ),
        (
            "Lim-Dûl's Hex",
            "{1}{B}",
            "Enchantment",
            "At the beginning of your upkeep, for each player, this enchantment deals 1 damage to that player unless they pay {B} or {3}.",
        ),
        (
            "Soul Barrier",
            "{2}{U}",
            "Enchantment",
            "Whenever an opponent casts a creature spell, this enchantment deals 2 damage to that player unless they pay {2}.",
        ),
    ] {
        let card = crate::compile_oracle_fixture(
            &serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000302",
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": type_line,
                "oracle_text": oracle_text,
                "keywords": if name == "Seizures" { vec!["Enchant"] } else { Vec::new() },
            })
            .to_string(),
            &ruleset,
        )
        .unwrap_or_else(|coverage| panic!("{name} coverage: {coverage:?}"));
        let linked_rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .unwrap_or_else(|error| panic!("{name} linked rules: {error}"));
        let catalog = crate::build_catalog(vec![card], &linked_rules)
            .unwrap_or_else(|error| panic!("{name} catalog: {error}"));
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }
}

fn assert_vertigo_compiles_damage_and_targeted_keyword_removal() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Vertigo",
            "Vertigo deals 2 damage to target creature with flying. That creature loses flying until end of turn.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Vertigo");
    let crate::AbilityAst::SpellEffects(spell) = &card.abilities[0].ast else {
        panic!("Vertigo spell AST")
    };
    assert!(matches!(
        spell.effects.as_slice(),
        [
            EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(2),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::RemoveKeyword {
                keyword: crate::GrantedKeyword::Flying,
                recipient: EffectRecipient::Target,
            },
        ]
    ));
    assert!(matches!(
        &spell.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_keywords,
            ..
        } if required_types == &[crate::PermanentType::Creature]
            && required_keywords == &[crate::GrantedKeyword::Flying]
    ));
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("Vertigo rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Vertigo catalog");
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Spell)
        .expect("Vertigo spell ability");
    let resolution = ability.programs.resolution.expect("Vertigo resolution");
    let program = catalog.program(resolution).expect("Vertigo program");
    assert!(program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    }));
    let contribution = catalog
        .abilities
        .iter()
        .find(|ability| ability.kind == crate::AbilityKind::Spell)
        .and_then(|ability| ability.programs.continuous.first())
        .and_then(|program| catalog.program(*program))
        .expect("Vertigo removal contribution");
    assert!(matches!(
        crate::decode_static_operation(contribution).expect("removal operation"),
        crate::StaticOperation::RemoveCapturedKeywordFromTarget {
            target_capture: 0,
            keyword_capture: 1,
        }
    ));
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Vertigo rules text"),
        "Vertigo deals 2 damage to target creature with flying. That creature loses flying until end of turn."
    );
}

fn assert_ghostly_flame_compiles_a_damage_source_color_override() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Ghostly Flame",
            "Black and/or red permanents and spells are colorless sources of damage.",
            "Enchantment",
        ),
        &ruleset,
    )
    .expect("Ghostly Flame");
    assert!(matches!(
        &card.abilities[0].ast,
        crate::AbilityAst::StaticEffects { effects, .. }
            if effects.as_slice()
                == [crate::EffectSpec::StaticDamageInterception {
                    source: crate::StaticDamageSource::Any,
                    recipient: crate::StaticDamageRecipient::Controller,
                    condition: crate::StaticDamageCondition::Always,
                    outcome: crate::StaticDamageOutcome::ColorlessSourceForColors {
                        mask: crate::ManaColor::Black.runtime_bit()
                            | crate::ManaColor::Red.runtime_bit(),
                    },
                }]
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
        .expect("Ghostly Flame rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Ghostly Flame catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report
            .plain_text(&catalog)
            .expect("Ghostly Flame rules text"),
        "Black and/or red permanents and spells are colorless sources of damage."
    );
}

include!("compiler_ice_prevention_tests.rs");
