use super::{compile_json_line, default_ruleset};
use crate::{CatalogRulesTextPolicy, DefinitionCatalog, compile_catalog, compile_oracle_fixture};
use serde_json::json;

#[test]
fn combat_role_pumps_compile_across_card_identities() {
    crate::compiler_triggers::attached_damage_actions::tests::assert_attached_damage_contract();
    crate::compiler_triggers::lowering::damage_recipient::tests::damaged_object_trigger_uses_typed_destroy_action();
    assert_controlled_pump_template_contract();
    crate::compiler_triggers::afflict::tests::afflict_compiles_renders_and_roundtrips_numeric_and_independent_instances();
    crate::compiler_triggers::ingest::tests::ingest_compiles_renders_and_roundtrips_independent_instances();
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_id, name, role, predicate) in [
        (
            "00000000-0000-4000-8000-000000000239",
            "Generic Attack Formation",
            "Attacking",
            vizier_rules::ObjectPredicate::Attacking,
        ),
        (
            "00000000-0000-4000-8000-000000000240",
            "Generic Block Formation",
            "Blocking",
            vizier_rules::ObjectPredicate::Blocking,
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{{1}}{{W}}","type_line":"Instant","oracle_text":"{role} creatures get +2/+1 until end of turn.","colors":["W"]}}"#
        );
        let compiled = compile_json_line(&source, &ruleset).expect(name);
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one object-set pump")
        };
        // Node lowering selects the combat role by the object predicate.
        assert_eq!(
            crate::compiler_drk_capability_tests::selected_set(&compiled),
            vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                predicate,
            ])
        );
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
    let selector = card.abilities[0]
        .static_selector
        .as_ref()
        .expect("affected set");
    assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
    assert!(selector.color.is_none());
    // The activated pump is node-lowered: it selects every creature, with
    // no combat role, and creates one effect for each of them.
    let pump = &card.abilities[1];
    assert!(crate::catalog_builder::display::is_node_lowered(pump));
    let steps = crate::compiler_drk_capability_tests::steps(pump);
    assert!(steps.contains(&crate::compiler_drk_capability_tests::Step::Int(-1)));
    assert!(
        steps.contains(&crate::compiler_drk_capability_tests::Step::Action(
            vizier_rules::ActionKind::CreateContinuousEffect
        ))
    );
    assert!(pump.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::SelectMatching {
            predicate: vizier_rules::ObjectPredicate::CardTypes(types),
            ..
        } if *types == crate::PermanentType::Creature.runtime_bit()
    )));
    assert!(!pump.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetAttacking
                    | vizier_rules::SelectorKind::ObjectsInSetBlocking,
                ..
            }
        )
    }));
    crate::compiler_triggers::blocked_pump::tests::assert_blocked_pump_contract();
    crate::compiler_triggers::bushido::tests::assert_bushido_contract();
    compile_temporary_pump_syntax_generically(&ruleset);
    compile_ice_temporary_pumps_to_typed_owners(&ruleset);
    compile_ice_cards_to_typed_owners(&ruleset);
    ice_source_combat_triggers_use_shared_typed_owners();
}

fn assert_source_combat_pump(card: &crate::CompiledCard, power: i64, toughness: i64) {
    let [ability] = card.abilities.as_slice() else {
        panic!("one printed trigger")
    };
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::BecomesBlocking);
    assert_eq!(
        trigger.additional_events,
        [crate::TriggerEventKind::BecomesBlocked]
    );
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert_trigger_pump(ability, power, toughness);
}

fn assert_trigger_pump(ability: &crate::CompiledAbility, power: i64, toughness: i64) {
    use vizier_rules::{ContributionKind, Operation};
    assert!(crate::catalog_builder::display::is_node_lowered(ability));
    let [change] = ability.continuous_programs.as_slice() else {
        panic!("one pump")
    };
    assert!(matches!(change.operations.as_slice(), [
        Operation::LoadCapture {capture_tag:1,out:p},
        Operation::LoadCapture {capture_tag:2,out:t},
        Operation::EmitContribution{kind:ContributionKind::ModifyPowerToughness,inputs},
        Operation::Return,
    ] if inputs.as_slice()==[*p,*t]));
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ValidateTarget { target, target_spec: 0 },
        Operation::ConstInt { out:p,value:x },
        Operation::ConstInt { out:t,value:y },
        Operation::Capture { capture_tag:0,value:affected },
        Operation::Capture { capture_tag:1,value:captured_p },
        Operation::Capture { capture_tag:2,value:captured_t },
        Operation::ConstDuration { value:vizier_rules::DurationKind::UntilEndOfTurn,.. },
        Operation::ApplyAction { kind:vizier_rules::ActionKind::CreateContinuousEffect,.. },
        Operation::Return,
    ] if *x==power && *y==toughness && target==affected && p==captured_p && t==captured_t));
}

fn compile_temporary_pump_syntax_generically(ruleset: &vizier_rules::Ruleset) {
    let cases = [
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000024a","name":"Generic Color Formation","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"White creatures you control get +2/+0 until end of turn.\nNonwhite creatures you control get -1/+3 until end of turn.","colors":["W"]}"#,
            "White creatures you control get +2/+0 until end of turn.\nNonwhite creatures you control get -1/+3 until end of turn.",
            None,
        ),
        (
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000024b","name":"Generic Block Growth","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +4/+1 until end of turn.","colors":["G"],"power":"2","toughness":"2"}"#,
            "Whenever this creature blocks or becomes blocked, it gets +4/+1 until end of turn.",
            Some((4, 1)),
        ),
    ];
    for (source, expected_text, pump) in cases {
        let compiled = compile_json_line(source, ruleset).expect("generic temporary pump");
        if let Some((power, toughness)) = pump {
            assert_source_combat_pump(&compiled, power, toughness);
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
    enum Case {
        Color,
        Targeted,
        Attacking,
        Blocking,
    }
    let cards = [
        (
            Case::Color,
            r#"{"oracle_id":"0fca46ec-ec1a-4e6c-bb0e-cdb834b38c92","name":"Battle Frenzy","layout":"normal","mana_cost":"{2}{R}","type_line":"Instant","oracle_text":"Green creatures you control get +1/+1 until end of turn.\nNongreen creatures you control get +1/+0 until end of turn.","colors":["R"],"collector_number":"175"}"#,
            "Green creatures you control get +1/+1 until end of turn.\nNongreen creatures you control get +1/+0 until end of turn.",
        ),
        (
            Case::Targeted,
            r#"{"oracle_id":"f1231def-96fb-4408-a0c9-25d6932d7ead","name":"Fanatical Fever","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Instant","oracle_text":"Target creature gets +3/+0 and gains trample until end of turn.","colors":["G"],"collector_number":"234"}"#,
            "Target creature gets +3/+0 and gains trample until end of turn.",
        ),
        (
            Case::Attacking,
            r#"{"oracle_id":"49c997d5-7b41-4faf-b898-58db19055671","name":"Stampede","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Instant","oracle_text":"Attacking creatures get +1/+0 and gain trample until end of turn.","colors":["G"],"collector_number":"265"}"#,
            "Attacking creatures get +1/+0 and gain trample until end of turn.",
        ),
        (
            Case::Blocking,
            r#"{"oracle_id":"a0daace2-92fc-4c7d-b497-94b4ba775559","name":"Chub Toad","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Frog","oracle_text":"Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.","colors":["G"],"power":"1","toughness":"1","collector_number":"229"}"#,
            "Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.",
        ),
    ];
    for (case, source, expected_text) in cards {
        let compiled = compile_json_line(source, ruleset).expect("ICE card");
        match case {
            Case::Color => {}
            Case::Targeted => {
                assert_eq!(
                    compiled.abilities[0].keywords,
                    [crate::GrantedKeyword::Trample]
                );
            }
            Case::Attacking => {
                assert_eq!(
                    compiled.abilities[0].keywords,
                    [crate::GrantedKeyword::Trample]
                );
                assert_eq!(
                    crate::compiler_drk_capability_tests::selected_set(&compiled),
                    vizier_rules::ObjectPredicate::All(vec![
                        vizier_rules::ObjectPredicate::CardTypes(
                            crate::PermanentType::Creature.runtime_bit()
                        ),
                        vizier_rules::ObjectPredicate::Attacking,
                    ])
                );
            }
            Case::Blocking => assert_source_combat_pump(&compiled, 2, 2),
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
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            )
        })
    }));
    assert!(
        merieke
            .abilities
            .iter()
            .any(
                |ability| ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::ZoneChange
                        && trigger
                            .additional_events
                            .contains(&crate::TriggerEventKind::BecomesUntapped)
                })
            )
    );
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

    let source = r#"{"oracle_id":"8c85887d-5935-46ec-a075-dc9f5133bb96","name":"Skeleton Ship","layout":"normal","mana_cost":"{3}{U}{B}","type_line":"Legendary Creature — Skeleton","oracle_text":"When you control no Islands, sacrifice Skeleton Ship.\n{T}: Put a -1/-1 counter on target creature.","power":"0","toughness":"3"}"#;
    let skeleton = compile_json_line(source, ruleset).expect("Skeleton Ship");
    let state = &skeleton.abilities[0];
    assert!(state.display.is_some());
    assert_eq!(
        state.spec.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::StateTrigger
    );
    let counter = &skeleton.abilities[1];
    assert_eq!(
        counter.spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert!(counter.spec.activation.as_ref().unwrap().taps_source);
    let constant = |register, expected| {
        counter.program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::ConstInt { out, value }
            if *out == register && *value == expected)
        })
    };
    assert!(
        counter
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CounterChange, inputs
                } if matches!(inputs.as_slice(), [_, kind, amount]
                    if constant(*kind, crate::CounterKind::MinusOneMinusOne.runtime_tag())
                        && constant(*amount, 1))
            ))
    );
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

    let jarkeld_source = r#"{"oracle_id":"64df77f6-4f7e-442a-971c-8ad3f7d1c979","name":"General Jarkeld","layout":"normal","mana_cost":"{3}{W}","type_line":"Legendary Creature — Human Soldier","oracle_text":"{T}: Choose two target blocked attacking creatures. If each of those creatures could be blocked by all creatures that the other is blocked by, each creature that's blocking exactly one of those attacking creatures stops blocking it and is blocking the other attacking creature. Activate only during the declare blockers step.","power":"1","toughness":"2"}"#;
    let jarkeld = compile_json_line(jarkeld_source, ruleset).expect("General Jarkeld");
    let [jarkeld_ability] = jarkeld.abilities.as_slice() else {
        panic!("one General Jarkeld ability")
    };
    assert!(
        jarkeld_ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ReassignCombatBlocks,
                    ..
                }
            ))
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
    let sorrow = crate::compile_oracle_fixture(sorrow, ruleset).expect("Sorrow's Path");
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
    assert!(
        reassignment
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::ReassignCombatBlocks,
                    ..
                }
            ))
    );
    let source = r#"{"oracle_id":"8364cf93-c323-46f4-854f-ae872e484438","name":"Márton Stromgald","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Legendary Creature — Human Knight","oracle_text":"Whenever Márton Stromgald attacks, other attacking creatures get +1/+1 until end of turn for each attacking creature other than Márton Stromgald.\nWhenever Márton Stromgald blocks, other blocking creatures get +1/+1 until end of turn for each blocking creature other than Márton Stromgald.","power":"1","toughness":"1"}"#;
    assert_marton_node_roles(source, ruleset);
    let marton = compile_json_line(source, ruleset).expect("Márton Stromgald");
    let linked = crate::ruleset_for_cards(ruleset, std::slice::from_ref(&marton)).unwrap();
    let catalog = crate::build_catalog(vec![marton], &linked).unwrap();
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Whenever Márton Stromgald attacks, other attacking creatures get +1/+1 until end of turn for each attacking creature other than Márton Stromgald.\nWhenever Márton Stromgald blocks, other blocking creatures get +1/+1 until end of turn for each blocking creature other than Márton Stromgald."
    );
}

fn assert_marton_node_roles(source: &str, ruleset: &vizier_rules::Ruleset) {
    use crate::TriggerEventKind::{AttackersDeclared, BecomesBlocking};
    use vizier_rules::{ObjectPredicate, Operation};
    let marton = compile_json_line(source, ruleset).expect("Márton Stromgald");
    assert_eq!(marton.abilities.len(), 2);
    for (ability, (event, role)) in marton.abilities.iter().zip([
        (AttackersDeclared, ObjectPredicate::Attacking),
        (BecomesBlocking, ObjectPredicate::Blocking),
    ]) {
        assert!(crate::catalog_builder::display::is_node_lowered(ability));
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, event);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        let expected = ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
            ObjectPredicate::Not(Box::new(ObjectPredicate::SameObject(0))),
            role,
        ]);
        // The power count, toughness count and recipients all exclude the source.
        assert_eq!(ability.program.operations.iter().filter(|operation|
            matches!(operation, Operation::SelectMatching {predicate, ..} if predicate == &expected)
        ).count(), 3);
    }
}

fn ice_source_combat_triggers_use_shared_typed_owners() {
    let ruleset = default_ruleset().expect("ruleset");
    let aurochs = crate::compiler::compile_oracle_fixture(
        r#"{"oracle_id":"3961ef7c-4eb4-482e-9cda-d49d6a29c5a9","name":"Aurochs","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Aurochs","oracle_text":"Trample\nWhenever this creature attacks, it gets +1/+0 until end of turn for each other attacking Aurochs.","power":"2","toughness":"3","keywords":["Trample"]}"#,
        &ruleset,
    )
    .expect("Aurochs");
    let [aurochs_trigger] = aurochs.abilities.as_slice() else {
        panic!("Aurochs trigger");
    };
    assert_eq!(
        aurochs_trigger
            .spec
            .trigger
            .as_ref()
            .expect("Aurochs trigger spec")
            .event,
        crate::TriggerEventKind::AttackersDeclared
    );

    let woolly = compile_json_line(
        r#"{"oracle_id":"811c6f52-03cb-49a9-a3c7-7f4ae40e7155","name":"Woolly Spider","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Creature — Spider","oracle_text":"Reach\nWhenever this creature blocks a creature with flying, this creature gets +0/+2 until end of turn.","power":"2","toughness":"3","keywords":["Reach"]}"#,
        &ruleset,
    )
    .expect("Woolly Spider");
    let [woolly_trigger] = woolly.abilities.as_slice() else {
        panic!("Woolly Spider trigger");
    };
    assert_trigger_pump(woolly_trigger, 0, 2);

    let generic = compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000891","name":"Generic Keyword Blocker","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"Whenever this creature blocks a creature with first strike, this creature gets +1/+3 until end of turn.","power":"2","toughness":"2","keywords":[]}"#,
        &ruleset,
    )
    .expect("generic keyword blocker");
    let [generic_trigger] = generic.abilities.as_slice() else {
        panic!("generic keyword blocker trigger");
    };
    assert_trigger_pump(generic_trigger, 1, 3);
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

/// Node lowering owns the controlled pump: it selects the controller's
/// creatures by the object predicate as the spell resolves, captures the
/// constant changes and prints the Oracle text.
fn assert_controlled_pump_template_contract() {
    let ruleset = default_ruleset().unwrap();
    for (power, toughness) in [(1, 0), (0, 4), (2, 1), (2, 2)] {
        let text = format!("Creatures you control get +{power}/+{toughness} until end of turn.");
        let source = json!({
            "oracle_id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
            "name": "Generic Formation", "layout": "normal", "mana_cost": "{1}{W}",
            "type_line": "Instant", "oracle_text": text, "keywords": [],
        });
        let card = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        assert_eq!(
            crate::compiler_drk_capability_tests::selected_set(&card),
            vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::ControlledBy(0),
            ])
        );
        assert_eq!(
            crate::compiler_drk_capability_tests::set_change(&card),
            [power, toughness]
        );
        let catalog = controlled_pump_catalog(&text);
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
