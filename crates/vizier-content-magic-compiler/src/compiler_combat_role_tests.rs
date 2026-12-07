use super::{compile_json_line, default_ruleset};
use crate::EffectSpec;
use crate::{
    CatalogRulesTextPolicy, DefinitionCatalog, compile_catalog, compile_oracle_fixture,
    decode_spell_pump_controlled,
};
use serde_json::json;

fn bushido_class_decoder_requires_the_complete_intrinsic_graph() {
    let ruleset = default_ruleset().unwrap();
    for (text, amount) in [
        ("Bushido 0", Some(0)),
        ("Bushido 2", Some(2)),
        (
            "Whenever this creature blocks or becomes blocked, it gets +1/+2 until end of turn.",
            None,
        ),
        (
            "Whenever this creature attacks, it gets +2/+2 until end of turn.",
            None,
        ),
    ] {
        let source = json!({
            "oracle_id": "00000000-0000-4000-8000-00000000b049",
            "name": "Generic Combatant", "layout": "normal", "type_line": "Creature",
            "power": "2", "toughness": "3", "oracle_text": text,
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert_eq!(crate::decode_bushido(&catalog, ability), amount);
        let mut changed = ability.clone();
        changed.trigger.as_mut().unwrap().additional_events.clear();
        assert_eq!(crate::decode_bushido(&catalog, &changed), None);
        let mut changed = ability.clone();
        changed.trigger.as_mut().unwrap().exclude_source = true;
        assert_eq!(crate::decode_bushido(&catalog, &changed), None);
        let mut changed = ability.clone();
        changed.programs.continuous.clear();
        assert_eq!(crate::decode_bushido(&catalog, &changed), None);
        let mut changed = ability.clone();
        changed.captures.clear();
        assert_eq!(crate::decode_bushido(&catalog, &changed), None);
    }
}

#[test]
fn combat_role_pumps_compile_across_card_identities() {
    bushido_class_decoder_requires_the_complete_intrinsic_graph();
    crate::compiler_triggers::attached_damage_actions::tests::assert_attached_damage_contract();
    crate::compiler_triggers::lowering::damage_recipient::tests::damaged_object_trigger_uses_typed_destroy_action();
    assert_controlled_pump_template_contract();
    assert_trample_pump_template_contract();
    crate::compiler_triggers::afflict::tests::afflict_compiles_renders_and_roundtrips_numeric_and_independent_instances();
    crate::compiler_triggers::afflict::tests::afflict_renderer_rejects_trigger_and_effect_mutants();
    crate::compiler_triggers::ingest::tests::ingest_compiles_renders_and_roundtrips_independent_instances();
    crate::compiler_triggers::ingest::tests::ingest_refuses_mutated_programs();
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_id, name, role, selector) in [
        (
            "00000000-0000-4000-8000-000000000239",
            "Generic Attack Formation",
            "Attacking",
            vizier_rules::SelectorKind::ObjectsInSetAttacking,
        ),
        (
            "00000000-0000-4000-8000-000000000240",
            "Generic Block Formation",
            "Blocking",
            vizier_rules::SelectorKind::ObjectsInSetBlocking,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}{{W}}","type_line":"Instant","oracle_text":"{role} creatures get +2/+1 until end of turn.","colors":["W"]}}"#
        );
        let compiled = compile_json_line(&source, &ruleset).expect(name);
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one object-set pump")
        };
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { selection: crate::MagicCharacteristicSetSelection { attacking, blocking, .. }, .. })] if *attacking != *blocking
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Select { selector: actual, .. } if *actual == selector
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ForEach { operations, .. }
                if operations.iter().any(|nested| matches!(
                    nested,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
        )));
    }

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000176","name":"Any Global Pump","layout":"normal","mana_cost":"{2}{G}","type_line":"Enchantment","oracle_text":"All creatures get -1/-0.\n{1}{G}: All creatures get -1/-0 until end of turn."}"#;
    let card = compile_json_line(source, &ruleset).expect("global pumps");
    assert_eq!(card.abilities.len(), 2);
    assert!(matches!(
        card.abilities[0].spec.effects.as_slice(),
        [EffectSpec::StaticPowerToughness {
            power: -1,
            toughness: 0,
            selector,
            keyword: None,
        }] if selector.permanent_types == [crate::PermanentType::Creature]
            && selector.color.is_none()
    ));
    assert!(matches!(
        card.abilities[1].spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes: crate::CharacteristicValues {
                    values: [
                        crate::NumberExpr::Constant(-1),
                        crate::NumberExpr::Constant(0)
                    ],
                    keys: std::marker::PhantomData
                },
                selection: crate::MagicCharacteristicSetSelection {
                    color: None,
                    attacking: false,
                    blocking: false,
                    exclude_source: false,
                    ..
                },
                scale_by_count: false,
                ..
            }
        )]
    ));
    assert!(
        !card.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetAttacking
                            | vizier_rules::SelectorKind::ObjectsInSetBlocking,
                        ..
                    }
                )
            })
    );
    crate::compiler_triggers::blocked_pump::tests::assert_blocked_pump_contract();
    crate::compiler_triggers::bushido::tests::assert_bushido_contract();
    compile_temporary_pump_syntax_generically(&ruleset);
    compile_ice_temporary_pumps_to_typed_owners(&ruleset);
    compile_ice_cards_to_typed_owners(&ruleset);
    ice_source_combat_triggers_use_shared_typed_owners();
}

fn compile_temporary_pump_syntax_generically(ruleset: &vizier_rules::Ruleset) {
    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000024a","name":"Generic Color Formation","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"White creatures you control get +2/+0 until end of turn.\nNonwhite creatures you control get -1/+3 until end of turn.","colors":["W"]}"#,
            "White creatures you control get +2/+0 until end of turn.\nNonwhite creatures you control get -1/+3 until end of turn.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000024b","name":"Generic Block Growth","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +4/+1 until end of turn.","colors":["G"],"power":"2","toughness":"2"}"#,
            "Whenever this creature blocks or becomes blocked, it gets +4/+1 until end of turn.",
        ),
    ];
    for (source, expected_text) in cases {
        let compiled = compile_json_line(source, ruleset).expect("generic temporary pump");
        match compiled.card.name.as_str() {
            "Generic Color Formation" => {
                let [first, second] = compiled.abilities[0].spec.effects.as_slice() else {
                    panic!("paired color pumps")
                };
                assert!(matches!(
                    first,
                    EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { changes: crate::CharacteristicValues { values: [crate::NumberExpr::Constant(2), crate::NumberExpr::Constant(0)], keys: std::marker::PhantomData }, selection: crate::MagicCharacteristicSetSelection { selector: Some(selector), .. }, .. }) if selector.color == Some(crate::PermanentSetColor::Constant(crate::ManaColor::White))
                        && !selector.color_negated
                ));
                assert!(matches!(
                    second,
                    EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { changes: crate::CharacteristicValues { values: [crate::NumberExpr::Constant(-1), crate::NumberExpr::Constant(3)], keys: std::marker::PhantomData }, selection: crate::MagicCharacteristicSetSelection { selector: Some(selector), .. }, .. }) if selector.color == Some(crate::PermanentSetColor::Constant(crate::ManaColor::White))
                        && selector.color_negated
                ));
            }
            "Generic Block Growth" => assert!(matches!(
                compiled.abilities[0].spec.effects.as_slice(),
                [EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(4),
                    toughness: crate::NumberExpr::Constant(1),
                    recipient: crate::EffectRecipient::Source,
                }]
            )),
            name => panic!("unexpected generic card {name}"),
        }
        let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        if let Err(error) = crate::catalog_ability_shapes(&catalog) {
            panic!(
                "valid temporary-pump ability shape for {expected_text}: {error:?}; {:#?}",
                catalog.abilities
            );
        }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            expected_text
        );
    }
}

fn compile_ice_temporary_pumps_to_typed_owners(ruleset: &vizier_rules::Ruleset) {
    let cards = [
        (
            r#"{"oracle_id":"0fca46ec-ec1a-4e6c-bb0e-cdb834b38c92","name":"Battle Frenzy","layout":"normal","mana_cost":"{2}{R}","type_line":"Instant","oracle_text":"Green creatures you control get +1/+1 until end of turn.\nNongreen creatures you control get +1/+0 until end of turn.","colors":["R"],"collector_number":"175"}"#,
            "Green creatures you control get +1/+1 until end of turn.\nNongreen creatures you control get +1/+0 until end of turn.",
        ),
        (
            r#"{"oracle_id":"f1231def-96fb-4408-a0c9-25d6932d7ead","name":"Fanatical Fever","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Instant","oracle_text":"Target creature gets +3/+0 and gains trample until end of turn.","colors":["G"],"collector_number":"234"}"#,
            "Target creature gets +3/+0 and gains trample until end of turn.",
        ),
        (
            r#"{"oracle_id":"49c997d5-7b41-4faf-b898-58db19055671","name":"Stampede","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Instant","oracle_text":"Attacking creatures get +1/+0 and gain trample until end of turn.","colors":["G"],"collector_number":"265"}"#,
            "Attacking creatures get +1/+0 and gain trample until end of turn.",
        ),
        (
            r#"{"oracle_id":"a0daace2-92fc-4c7d-b497-94b4ba775559","name":"Chub Toad","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Frog","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.","colors":["G"],"power":"1","toughness":"1","collector_number":"229"}"#,
            "Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.",
        ),
    ];
    for (source, expected_text) in cards {
        let compiled = compile_json_line(source, ruleset).expect("ICE card");
        match compiled.card.name.as_str() {
            "Battle Frenzy" => {
                let [ability] = compiled.abilities.as_slice() else {
                    panic!("one linked object-set pump ability")
                };
                assert!(matches!(
                    ability.spec.effects.as_slice(),
                    [
                        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { selection: crate::MagicCharacteristicSetSelection { attacking: false, blocking: false, selector: Some(first), .. }, rider: None, .. }),
                        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { selection: crate::MagicCharacteristicSetSelection { attacking: false, blocking: false, selector: Some(second), .. }, rider: None, .. })
                    ] if first.controller == Some(crate::EffectRecipient::AbilityController)
                        && second.controller == Some(crate::EffectRecipient::AbilityController)
                        && first.permanent_types == [crate::PermanentType::Creature]
                        && second.permanent_types == [crate::PermanentType::Creature]
                ));
                assert!(ability.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::Select {
                            selector: vizier_rules::SelectorKind::ObjectsInSetWithColor,
                            ..
                        }
                    )
                }));
                assert!(ability.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::Select {
                            selector:
                                vizier_rules::SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
                            ..
                        }
                    )
                }));
            }
            "Fanatical Fever" => assert!(matches!(
                compiled.abilities[0].spec.effects.as_slice(),
                [
                    EffectSpec::Pump {
                        recipient: crate::EffectRecipient::Target,
                        ..
                    },
                    EffectSpec::GrantKeyword {
                        keyword: crate::GrantedKeyword::Trample,
                        recipient: crate::EffectRecipient::Target,
                    }
                ]
            )),
            "Stampede" => assert!(matches!(
                compiled.abilities[0].spec.effects.as_slice(),
                [EffectSpec::Primitive(
                    crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                        selection: crate::MagicCharacteristicSetSelection {
                            attacking: true,
                            blocking: false,
                            selector: None,
                            ..
                        },
                        rider: Some(crate::GrantedKeyword::Trample),
                        ..
                    }
                )]
            )),
            "Chub Toad" => {
                assert!(matches!(
                    compiled.abilities[0].spec.effects.as_slice(),
                    [EffectSpec::Pump {
                        recipient: crate::EffectRecipient::Source,
                        ..
                    }]
                ));
                let trigger = compiled.abilities[0]
                    .spec
                    .trigger
                    .as_ref()
                    .expect("trigger");
                assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocking);
                assert_eq!(
                    trigger.additional_events,
                    [crate::TriggerEventKind::BecomesBlocked]
                );
                assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            }
            name => panic!("unexpected card {name}"),
        }
        let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            expected_text
        );
    }
}

fn compile_ice_cards_to_typed_owners(ruleset: &vizier_rules::Ruleset) {
    let merieke = compile_json_line(
        r#"{"oracle_id":"288fdfbb-1236-4732-afd7-e7eaba860007","name":"Merieke Ri Berit","layout":"normal","mana_cost":"{W}{U}{B}","type_line":"Legendary Creature — Human","oracle_text":"Merieke Ri Berit doesn't untap during your untap step.\n{T}: Gain control of target creature for as long as you control Merieke Ri Berit. When Merieke Ri Berit leaves the battlefield or becomes untapped, destroy that creature. It can't be regenerated.","power":"1","toughness":"1"}"#,
        ruleset,
    )
    .expect("Merieke Ri Berit");
    assert!(merieke.abilities.iter().any(|ability| {
        ability.syntax_form == "static.does_not_untap_during_controller_untap_step"
            && ability.mechanic_id == "turn.untap_restriction"
    }));
    assert!(merieke.abilities.iter().any(|ability| {
        ability.syntax_form == "activated.gain_control_and_delayed_destroy_on_source_release"
            && ability.mechanic_id
                == "continuous.gain_control_and_delayed_destroy_on_source_release"
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                        ..
                    }
                )
            })
    }));
    let linked =
        crate::ruleset_for_cards(ruleset, std::slice::from_ref(&merieke)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![merieke.clone()], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Merieke Ri Berit doesn't untap during your untap step.\n{T}: Gain control of target creature for as long as you control Merieke Ri Berit. When Merieke Ri Berit leaves the battlefield or becomes untapped, destroy that creature. It can't be regenerated."
    );

    let skeleton = compile_json_line(
        r#"{"oracle_id":"8c85887d-5935-46ec-a075-dc9f5133bb96","name":"Skeleton Ship","layout":"normal","mana_cost":"{3}{U}{B}","type_line":"Legendary Creature — Skeleton","oracle_text":"When you control no Islands, sacrifice Skeleton Ship.\n{T}: Put a -1/-1 counter on target creature.","power":"0","toughness":"3"}"#,
        ruleset,
    )
    .expect("Skeleton Ship");
    assert!(
        skeleton
            .abilities
            .iter()
            .any(|ability| { ability.mechanic_id == "trigger.state_sacrifice_source" })
    );
    let counter = skeleton
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "counter.change_target")
        .expect("target counter ability");
    assert!(matches!(
        counter.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                counter: Some(crate::CounterKind::MinusOneMinusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                ..
            }
        )]
    ));
    let linked =
        crate::ruleset_for_cards(ruleset, std::slice::from_ref(&skeleton)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![skeleton.clone()], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "When you control no Islands, sacrifice Skeleton Ship.\n{T}: Put a -1/-1 counter on target creature."
    );

    let jarkeld = compile_json_line(
        r#"{"oracle_id":"64df77f6-4f7e-442a-971c-8ad3f7d1c979","name":"General Jarkeld","layout":"normal","mana_cost":"{3}{W}","type_line":"Legendary Creature — Human Soldier","oracle_text":"{T}: Choose two target blocked attacking creatures. If each of those creatures could be blocked by all creatures that the other is blocked by, each creature that's blocking exactly one of those attacking creatures stops blocking it and is blocking the other attacking creature. Activate only during the declare blockers step.","power":"1","toughness":"2"}"#,
        ruleset,
    )
    .expect("General Jarkeld");
    let [jarkeld_ability] = jarkeld.abilities.as_slice() else {
        panic!("one General Jarkeld ability")
    };
    assert_eq!(
        jarkeld_ability.mechanic_id,
        "combat.reassign_blocks_between_attackers"
    );
    assert_eq!(
        jarkeld_ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::BlockedAttackingCreature
    );
    assert_eq!(jarkeld_ability.spec.targets[0].minimum, 2);
    assert_eq!(jarkeld_ability.spec.targets[0].maximum, 2);
    let activation = jarkeld_ability
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(activation.taps_source);
    assert_eq!(
        activation.timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
    );

    let sorrow = include_str!("../../../fixtures/cards/sets/DRK/candidates.jsonl")
        .lines()
        .find(|line| line.contains("5419eae0-3c12-4748-9cf8-d927752e527e"))
        .expect("Sorrow's Path fixture");
    let sorrow = compile_json_line(sorrow, ruleset).expect("Sorrow's Path");
    let reassignment = sorrow
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("blocker reassignment activation");
    assert_eq!(
        reassignment.spec.targets[0].predicate,
        crate::TargetSpecPredicate::SameController(Box::new(
            crate::TargetSpecPredicate::BlockingCreatureControlledBy(
                crate::TargetSpecControllerRelation::OpponentOfSourceController,
            ),
        )),
    );
    assert!(matches!(
        reassignment.spec.effects.as_slice(),
        [EffectSpec::ReassignCombatBlocks {
            exchange_attackers: true
        }]
    ));
    let marton = compile_json_line(
        r#"{"oracle_id":"8364cf93-c323-46f4-854f-ae872e484438","name":"Márton Stromgald","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Legendary Creature — Human Knight","oracle_text":"Whenever Márton Stromgald attacks, other attacking creatures get +1/+1 until end of turn for each attacking creature other than Márton Stromgald.\nWhenever Márton Stromgald blocks, other blocking creatures get +1/+1 until end of turn for each blocking creature other than Márton Stromgald.","power":"1","toughness":"1"}"#,
        ruleset,
    )
    .expect("Márton Stromgald");
    assert_eq!(marton.abilities.len(), 2);
    assert!(marton.abilities.iter().all(|ability| {
        ability.syntax_form == "trigger.source_combat_role_pump_by_count"
            && ability.mechanic_id == "continuous.other_combat_role_pump_by_count"
            && matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::Primitive(
                    crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                        selection: crate::MagicCharacteristicSetSelection {
                            exclude_source: true,
                            ..
                        },
                        scale_by_count: true,
                        ..
                    }
                )]
            )
    }));
    let linked =
        crate::ruleset_for_cards(ruleset, std::slice::from_ref(&marton)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![marton.clone()], &linked).expect("catalog");
    assert_combat_count_renderer_rejects_changed_programs(&catalog);
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Whenever Márton Stromgald attacks, other attacking creatures get +1/+1 until end of turn for each attacking creature other than Márton Stromgald.\nWhenever Márton Stromgald blocks, other blocking creatures get +1/+1 until end of turn for each blocking creature other than Márton Stromgald."
    );
}

fn assert_combat_count_renderer_rejects_changed_programs(
    catalog: &vizier_content_magic::DefinitionCatalog,
) {
    use vizier_rules::{Operation, ProgramKind, SelectorKind};
    for fault in 0..3 {
        let mut changed = catalog.clone();
        let resolution = changed
            .programs
            .iter_mut()
            .find(|program| program.kind == ProgramKind::TriggerResolution)
            .unwrap();
        if fault == 0 {
            let operation = resolution
                .operations
                .iter_mut()
                .find(|operation| {
                    matches!(
                        operation,
                        Operation::Select {
                            selector: SelectorKind::ObjectsInSetAttacking,
                            ..
                        }
                    )
                })
                .unwrap();
            let Operation::Select { selector, .. } = operation else {
                unreachable!()
            };
            *selector = SelectorKind::ObjectsInSetBlocking;
        } else {
            let Operation::ForEach { operations, .. } = resolution
                .operations
                .iter_mut()
                .find(|operation| matches!(operation, Operation::ForEach { .. }))
                .unwrap()
            else {
                unreachable!()
            };
            if fault == 1 {
                let Operation::ConstInt { value, .. } = operations
                    .iter_mut()
                    .find(|operation| matches!(operation, Operation::ConstInt { value: 1, .. }))
                    .unwrap()
                else {
                    unreachable!()
                };
                *value = 2;
            } else {
                let Operation::CheckedMultiply { left, right, .. } = operations
                    .iter_mut()
                    .find(|operation| matches!(operation, Operation::CheckedMultiply { .. }))
                    .unwrap()
                else {
                    unreachable!()
                };
                *right = *left;
            }
        }
        let report = crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
            .render_card(changed.cards[0].id);
        assert!(
            !report.is_complete(),
            "combat count renderer accepted fault {fault}"
        );
    }
}

fn ice_source_combat_triggers_use_shared_typed_owners() {
    let ruleset = default_ruleset().expect("ruleset");
    let aurochs = compile_json_line(
        r#"{"oracle_id":"3961ef7c-4eb4-482e-9cda-d49d6a29c5a9","name":"Aurochs","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Aurochs","oracle_text":"Trample\nWhenever this creature attacks, it gets +1/+0 until end of turn for each other attacking Aurochs.","power":"2","toughness":"3","keywords":["Trample"]}"#,
        &ruleset,
    )
    .expect("Aurochs");
    let [aurochs_trigger] = aurochs.abilities.as_slice() else {
        panic!("Aurochs trigger");
    };
    assert_eq!(
        aurochs_trigger.syntax_form,
        "trigger.source_combat_role_pump_by_subtype_count"
    );
    assert_eq!(
        aurochs_trigger.mechanic_id,
        "continuous.source_combat_role_pump_by_subtype_count"
    );
    assert!(matches!(
        aurochs_trigger.spec.effects.as_slice(),
        [EffectSpec::CombatCountPowerToughness {
            power: crate::NumberExpr::Constant(1),
            toughness: crate::NumberExpr::Constant(0),
            count: crate::CombatCountSpec::OtherParticipantsWithSubtype {
                role: crate::CombatParticipationRole::Attacker,
                subtype,
            },
            recipient: crate::EffectRecipient::Source,
        }] if subtype == "Aurochs"
    ));
    assert_eq!(
        aurochs_trigger
            .spec
            .trigger
            .as_ref()
            .expect("Aurochs trigger spec")
            .event,
        crate::TriggerEventKind::AttackersDeclared
    );
    assert!(aurochs_trigger.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
                ..
            }
        )
    }));

    let woolly = compile_json_line(
        r#"{"oracle_id":"811c6f52-03cb-49a9-a3c7-7f4ae40e7155","name":"Woolly Spider","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Creature — Spider","oracle_text":"Reach\nWhenever this creature blocks a creature with flying, this creature gets +0/+2 until end of turn.","power":"2","toughness":"3","keywords":["Reach"]}"#,
        &ruleset,
    )
    .expect("Woolly Spider");
    let [woolly_trigger] = woolly.abilities.as_slice() else {
        panic!("Woolly Spider trigger");
    };
    assert_eq!(
        woolly_trigger.syntax_form,
        "trigger.source_blocks_keyword_pump"
    );
    assert_eq!(
        woolly_trigger.mechanic_id,
        "continuous.source_power_toughness_until_end_of_turn"
    );
    assert!(matches!(
        woolly_trigger.spec.effects.as_slice(),
        [EffectSpec::Pump {
            power: crate::NumberExpr::Constant(0),
            toughness: crate::NumberExpr::Constant(2),
            recipient: crate::EffectRecipient::Source,
        }]
    ));

    let generic = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000891","name":"Generic Keyword Blocker","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"Whenever this creature blocks a creature with first strike, this creature gets +1/+3 until end of turn.","power":"2","toughness":"2","keywords":[]}"#,
        &ruleset,
    )
    .expect("generic keyword blocker");
    let [generic_trigger] = generic.abilities.as_slice() else {
        panic!("generic keyword blocker trigger");
    };
    assert!(matches!(
        generic_trigger.spec.effects.as_slice(),
        [EffectSpec::Pump {
            power: crate::NumberExpr::Constant(1),
            toughness: crate::NumberExpr::Constant(3),
            recipient: crate::EffectRecipient::Source,
        }]
    ));
    assert!(matches!(
        generic_trigger
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.object_filter.as_ref()),
        Some(crate::TargetSpecPredicate::PermanentCharacteristics {
            required_keywords,
            ..
        }) if required_keywords == &[crate::GrantedKeyword::FirstStrike]
    ));
    assert_eq!(
        woolly_trigger.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    assert_eq!(
        generic_trigger.program.kind,
        vizier_rules::ProgramKind::TriggerResolution
    );
    let activated = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000892","name":"Generic Self Pump","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Beast","oracle_text":"{G}: This creature gets +1/+0 until end of turn.","power":"2","toughness":"2","keywords":[]}"#,
        &ruleset,
    )
    .expect("generic activated self pump");
    let [activated_pump] = activated.abilities.as_slice() else {
        panic!("generic activated self pump ability");
    };
    assert_eq!(
        activated_pump.program.kind,
        vizier_rules::ProgramKind::Resolution
    );
    let trigger = woolly_trigger
        .spec
        .trigger
        .as_ref()
        .expect("Woolly trigger");
    assert_eq!(trigger.event, crate::TriggerEventKind::CombatBlock);
    assert_eq!(trigger.subject, crate::TriggerSubject::CombatBlocker);
    assert!(matches!(
        trigger.object_filter.as_ref(),
        Some(crate::TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_keywords,
            ..
        }) if required_types == &[crate::PermanentType::Creature]
            && required_keywords == &[crate::GrantedKeyword::Flying]
    ));

    for (card, expected) in [
        (
            aurochs,
            "Trample\nWhenever this creature attacks, it gets +1/+0 until end of turn for each other attacking Aurochs.",
        ),
        (
            woolly,
            "Reach\nWhenever this creature blocks a creature with flying, this creature gets +0/+2 until end of turn.",
        ),
        (
            generic,
            "Whenever this creature blocks a creature with first strike, this creature gets +1/+3 until end of turn.",
        ),
    ] {
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ICE combat ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("ICE combat catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("ICE combat rules text"),
            expected
        );
    }
}

fn controlled_pump_catalog(text: &str) -> DefinitionCatalog {
    let source = json!({
        "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
        "name": "Generic Formation", "layout": "normal", "mana_cost": "{1}{W}",
        "type_line": "Instant", "oracle_text": text, "keywords": [],
    });
    let ruleset = default_ruleset().unwrap();
    let compiled = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    compile_catalog(
        &ruleset,
        vec![compiled],
        None,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    )
    .unwrap()
    .catalog
}

fn assert_controlled_pump_template_contract() {
    for (power, toughness) in [(1, 0), (0, 4), (2, 1), (2, 2)] {
        let catalog = controlled_pump_catalog(&format!(
            "Creatures you control get +{power}/+{toughness} until end of turn."
        ));
        let shape = decode_spell_pump_controlled(&catalog, &catalog.abilities[0]).unwrap();
        assert_eq!((shape.power, shape.toughness), (power, toughness));
    }
    for text in [
        "All creatures get +1/+1 until end of turn.",
        "Other creatures you control get +1/+1 until end of turn.",
        "Attacking creatures get +1/+1 until end of turn.",
        "Creatures your opponents control get +1/+1 until end of turn.",
        "Creatures you control get +1/+1 and gain vigilance until end of turn.",
        "White creatures you control get +1/+1 until end of turn.",
    ] {
        let catalog = controlled_pump_catalog(text);
        assert!(
            decode_spell_pump_controlled(&catalog, &catalog.abilities[0]).is_none(),
            "{text}"
        );
    }
    let original = controlled_pump_catalog("Creatures you control get +1/+1 until end of turn.");
    let mut changed = original.clone();
    let continuous = changed.abilities[0].programs.continuous[0];
    changed.abilities[0].programs.continuous.push(continuous);
    assert!(decode_spell_pump_controlled(&changed, &changed.abilities[0]).is_none());
    let mut changed = original.clone();
    changed.abilities[0].traits.clear();
    assert!(decode_spell_pump_controlled(&changed, &changed.abilities[0]).is_none());
    let mut changed = original;
    let resolution = changed.abilities[0].programs.resolution.unwrap();
    changed.programs[resolution.index() as usize]
        .operations
        .insert(0, vizier_rules::Operation::Return);
    assert!(decode_spell_pump_controlled(&changed, &changed.abilities[0]).is_none());
}

fn assert_trample_pump_template_contract() {
    for (power, toughness) in [(3, 1), (4, 4), (3, 0), (2, 2)] {
        let catalog = controlled_pump_catalog(&format!(
            "Target creature gets +{power}/+{toughness} and gains trample until end of turn."
        ));
        let shape = crate::decode_spell_pump_trample(&catalog, &catalog.abilities[0]).unwrap();
        assert_eq!((shape.power, shape.toughness), (power, toughness));
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
    for text in [
        "Target creature gets +3/+1 until end of turn.",
        "Target creature gets +3/+1 and gains flying until end of turn.",
        "Target creature gets +3/+1 and gains trample until end of turn. Draw a card.",
    ] {
        let catalog = controlled_pump_catalog(text);
        assert!(
            catalog
                .abilities
                .iter()
                .all(|ability| { crate::decode_spell_pump_trample(&catalog, ability).is_none() }),
            "{text}"
        );
    }
    let original =
        controlled_pump_catalog("Target creature gets +3/+1 and gains trample until end of turn.");
    for mutation in 0..4 {
        let mut changed = original.clone();
        let ability = &mut changed.abilities[0];
        match mutation {
            0 => ability.traits.clear(),
            1 => ability.programs.continuous.reverse(),
            2 => ability.targets[0].minimum = 0,
            3 => {
                let id = ability.programs.resolution.unwrap();
                changed.programs[id.index() as usize]
                    .operations
                    .insert(0, vizier_rules::Operation::Return);
            }
            _ => unreachable!(),
        }
        assert!(crate::decode_spell_pump_trample(&changed, &changed.abilities[0]).is_none());
    }
}
