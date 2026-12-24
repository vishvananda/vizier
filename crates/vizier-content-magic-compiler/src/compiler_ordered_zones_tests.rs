use super::*;

#[test]
fn staged_sacrifice_search_compiles_from_composable_typed_parts() {
    let base = crate::default_ruleset().expect("base ruleset");
    let oracle_text = "Sacrifice an artifact. If you do, search your library for an artifact card. If that card's mana value is less than or equal to the sacrificed artifact's mana value, put it onto the battlefield. If it's greater, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle.";
    let source = serde_json::json!({
        "oracle_id": "dbe792f9-22be-4972-b418-99a6190c4421",
        "name": "Transmute Artifact",
        "layout": "normal",
        "mana_cost": "{U}{U}",
        "type_line": "Sorcery",
        "oracle_text": oracle_text,
    })
    .to_string();
    let input = serde_json::from_str(&source).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&input, &base);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&input)
    );
    let card = result.expect("staged search spell");
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let ability = &card.abilities[0];
    assert!(matches!(
        ability.spec.resolution_payment.as_ref().map(|value| &value.cost),
        Some(ResolutionPaymentCostSpec::DynamicGeneric(
            ResolutionNumberExpressionSpec::SubtractFloorZero { minuend, subtrahend }
        )) if matches!(minuend.as_ref(), ResolutionNumberExpressionSpec::ObjectManaValue { object_index: 1 })
            && matches!(subtrahend.as_ref(), ResolutionNumberExpressionSpec::ObjectManaValue { object_index: 0 })
    ));
    assert!(matches!(
        ability.spec.resolution_sacrifice.as_ref(),
        Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(types),
            ..
        }) if types == &[PermanentType::Artifact]
    ));
    assert!(matches!(
        ability.spec.resolution_object_choice.as_ref(),
        Some(ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Library,
                card_types,
                ..
            },
            minimum: 0,
            maximum: 1,
            reveal: false,
            ..
        }) if card_types == &[PermanentType::Artifact]
    ));
    assert_eq!(
        ability.program.parameters,
        vec![
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::ObjectSet),
        ]
    );
    assert!(
        ability
            .program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::ShuffleLibrary))
    );
    let alternate = ability
        .payment_alternate_program
        .as_ref()
        .expect("declined-payment movement");
    assert!(
        alternate
            .required_capabilities
            .contains(&Capability::OwnerQuery)
    );
    assert!(alternate.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )));

    let lore = r#"{"oracle_id":"00000000-0000-0000-0000-000000000111","name":"Any Repeated Graveyard Choice","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"Target opponent chooses a card in your graveyard. You may pay {G}. If you do, repeat this process except that opponent can't choose a card already chosen for Any Repeated Graveyard Choice. Then put the last chosen card into your hand."}"#;
    let lore = crate::compile_json_line(lore, &base).expect("repeated graveyard choice");
    assert!(
        lore.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::RepeatedRegionCardChoiceWithOptionalManaPayment,
                        continuation_slot: Some(0),
                        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                        ..
                    }
                )
            })
    );

    let ordering = r#"{"oracle_id":"00000000-0000-0000-0000-000000000110","name":"Any Hand Ordering","layout":"normal","mana_cost":"{3}{G}{G}","type_line":"Sorcery","oracle_text":"Target player chooses three cards from their hand and puts them on top of their library in any order."}"#;
    let ordering = crate::compile_oracle_fixture(ordering, &base).expect("hand ordering spell");
    assert!(matches!(
        ordering.abilities[0].program.operations.as_slice(),
        [Operation::ValidateTarget { .. }, ..]
    ));
    assert!(
        ordering.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Hand,
                    owner: Some(_),
                    ..
                }
            ))
    );
    assert!(
        ordering.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Library,
                    owner: Some(_),
                    ..
                }
            ))
    );
    base.verify(&ordering.abilities[0].program)
        .expect("hand ordering program");
    assert!(
        ordering.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::OrderRegionCardsIntoRegion,
                        continuation_slot: Some(0),
                        item_bound: 3,
                        ..
                    }
                )
            })
    );
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&ordering))
        .expect("linked hand ordering rules");
    let catalog = crate::build_catalog(vec![ordering], &linked).expect("hand ordering catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered
            .plain_text(&catalog)
            .expect("hand ordering rules text"),
        "Target player chooses three cards from their hand and puts them on top of their library in any order."
    );

    let near_miss = r#"{"oracle_id":"00000000-0000-4000-8000-00000000084d","name":"Mismatched Transmutation","layout":"normal","mana_cost":"{U}{U}","type_line":"Sorcery","oracle_text":"Sacrifice an artifact. If you do, search your library for an artifact card. If that card's mana value is less than or equal to the sacrificed creature's mana value, put it onto the battlefield. If it's greater, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle."}"#;
    assert_eq!(
        crate::audit_oracle_fixtures(near_miss, &base).cards[0].status,
        crate::CoverageStatus::Unsupported
    );
}

#[test]
fn controller_region_move_and_shuffle_is_typed_and_identity_independent() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000850","name":"Generic Memory Cane","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}, Exile this artifact: Shuffle your graveyard into your library."}"#;
    let base = crate::default_ruleset().expect("base ruleset");
    let card = crate::compile_oracle_fixture(source, &base).expect("region move card");
    let activation = card.abilities[0]
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(activation.taps_source);
    assert_eq!(
        activation.source_disposition,
        crate::ActivationSourceDisposition::Exile
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInRegion,
                        ..
                    }
                )
            })
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| { matches!(operation, Operation::Simultaneous { .. }) })
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ShuffleLibrary,
                        ..
                    }
                )
            })
    );
    assert!(
        !card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| { matches!(operation, Operation::NativeCall { .. }) })
    );

    let ruleset =
        crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("rules text"),
        "{T}, Exile this artifact: Shuffle your graveyard into your library."
    );

    let near_miss = source.replace(
        "Shuffle your graveyard into your library.",
        "Shuffle your graveyard into your hand.",
    );
    assert_eq!(
        crate::audit_oracle_fixtures(&near_miss, &base).cards[0].status,
        crate::CoverageStatus::Unsupported
    );

    let grove = r#"{"oracle_id":"00000000-0000-4000-8000-000000000306","name":"Generic Grove","layout":"normal","type_line":"Land","oracle_text":"{0}: You may put a basic Forest card from your hand onto the battlefield. Activate only as a sorcery and only once each turn."}"#;
    let grove =
        crate::compile_oracle_fixture(grove, &base).expect("optional basic Forest movement");
    assert!(grove.abilities[0].spec.resolution_object_choice.is_none());
    assert!(vizier_rules::choice_prefix::staged_sequence(
        &grove.abilities[0].program
    ));
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&grove))
        .expect("linked optional hand movement rules");
    crate::build_catalog(vec![grove], &linked).expect("optional hand movement catalog");

    let wizard = r#"{"oracle_id":"00000000-0000-4000-8000-000000000307","name":"Generic Goblin Wizard","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Goblin Wizard","oracle_text":"{T}: You may put a Goblin permanent card from your hand onto the battlefield."}"#;
    let wizard =
        crate::compile_oracle_fixture(wizard, &base).expect("optional Goblin permanent movement");
    let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&wizard))
        .expect("linked optional subtype hand movement rules");
    crate::build_catalog(vec![wizard], &linked).expect("optional subtype hand movement catalog");
}

#[test]
fn dependent_zone_targets_move_in_chosen_order_without_card_identity() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000851","name":"Generic Artifact Recovery","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Put any number of target artifact cards from target player's graveyard on top of their library in any order."}"#;
    let base = crate::default_ruleset().expect("base ruleset");
    let card = crate::compile_oracle_fixture(source, &base).expect("ordered target move card");
    let [player, cards] = card.abilities[0].spec.targets.as_slice() else {
        panic!("player and dependent card target groups");
    };
    assert!(matches!(player.predicate, TargetSpecPredicate::Player));
    assert!(matches!(
        cards,
        crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
            minimum: 0,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            predicate: TargetSpecPredicate::TargetPlayerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types,
                player_target_group: 1,
            },
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        } if card_types == &[PermanentType::Artifact]
    ));
    assert_eq!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::Select { selector, .. } => Some(*selector),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![SelectorKind::LegalTargetsInGroup]
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::MoveTargetsToRegionInChosenOrder,
                        ..
                    }
                )
            })
    );
    assert!(
        !card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::NativeCall { .. }))
    );

    let ruleset =
        crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("rules text"),
        "Put any number of target artifact cards from target player's graveyard on top of their library in any order."
    );

    let near_miss = source.replace("in any order", "in a random order");
    assert_eq!(
        crate::audit_oracle_fixtures(&near_miss, &base).cards[0].status,
        crate::CoverageStatus::Unsupported
    );
}

/// Whether a program reads an object's owner, in any nested block.
fn owner_query(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Query {
            kind: vizier_rules::QueryKind::Owner,
            ..
        } => true,
        Operation::Simultaneous { operations, .. } | Operation::ForEach { operations, .. } => {
            owner_query(operations)
        }
        _ => false,
    })
}

#[test]
fn exact_ordered_zone_clauses_are_identity_independent() {
    crate::compiler_pump_surveil_tests::targeted_pump_then_surveil_is_one_ordered_rendered_spell();
    crate::compiler_ordered_zones_surveil_composed_tests::destroy_then_surveil_is_one_spell_program_in_oracle_order();
    crate::compiler_activated::attached_effect::tests::compiles_aura_reattachment_with_attached_creature_exclusion();
    assert_attached_library_shuffle();
    super::scry::tests::check_scry_compilation();
    let tapped_aura = r#"{"oracle_id":"15d5b198-edbe-40f3-87e2-d72f7f0c58ab","name":"Dance of the Dead","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature card in a graveyard\nWhen this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Put enchanted creature card onto the battlefield tapped under your control and attach this Aura to it. When this Aura leaves the battlefield, that creature's controller sacrifices it.\nEnchanted creature gets +1/+1 and doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {1}{B}. If the player does, untap that creature.","keywords":["Enchant"]}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let tapped_aura =
        crate::compile_oracle_fixture(tapped_aura, &ruleset).expect("tapped reanimation");
    let entry = &tapped_aura.abilities[1];
    assert_eq!(
        vizier_content_magic::aura_reanimation::enters_tapped(&entry.program),
        Some(true)
    );
    ruleset
        .verify(&entry.program)
        .expect("tapped reanimation program");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&tapped_aura)).unwrap();
    let catalog = crate::build_catalog(vec![tapped_aura], &linked).unwrap();
    assert!(
        vizier_content_magic::aura_reanimation::linked_sacrifice(&catalog, catalog.abilities[1].id)
            .is_some()
    );
    target_library_reorder_inspects_before_reordering();

    let ruleset = crate::default_ruleset().expect("ruleset");
    let recall = crate::compile_json_line(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000018a","name":"Generic Recall","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Return all artifacts target player owns to their hand."}"#,
            &ruleset,
        )
        .expect("owned artifact return");
    // The selection reads the announced player as its owner input.
    let ability = &recall.abilities[0];
    assert_eq!(
        ability.selection_conjuncts(),
        [
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit()),
            vizier_rules::ObjectPredicate::OwnedBy(0),
        ]
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::SelectMatching { inputs, .. } if inputs == &[ability.program.parameters[0]]
    )));
    // Artifacts the player controls go to their owners' hands (rule
    // 400.3), so the move reads each artifact's owner.
    let near = crate::compile_json_line(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000018b","name":"Near Recall","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Return all artifacts target player controls to their hand."}"#,
            &ruleset,
        )
        .expect("controlled artifact return");
    let ability = &near.abilities[0];
    assert_eq!(
        ability.selection_conjuncts(),
        [
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Artifact.runtime_bit()),
            vizier_rules::ObjectPredicate::ControlledBy(0),
        ]
    );
    assert!(owner_query(&ability.program.operations));
}

#[test]
fn ordered_zone_cards_compile_from_oracle_text() {
    crate::compiler_ordered_zones::surveil::assert_surveil_examples();
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (index, source) in [
        r#"{"oracle_id":"c0d8fef4-65f4-4769-982d-b397d2b7e977","name":"Animate Dead","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature card in a graveyard\nWhen this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Return enchanted creature card to the battlefield under your control and attach this Aura to it. When this Aura leaves the battlefield, that creature's controller sacrifices it.\nEnchanted creature gets -1/-0.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"c358b9e2-524c-434b-b3fa-74d2aa6d1df7","name":"Nether Shadow","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Spirit","oracle_text":"Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.","keywords":["Haste"],"power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"51ca5965-ae39-4e51-8948-9a230a03f906","name":"Kudzu","layout":"normal","mana_cost":"{1}{G}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhen enchanted land becomes tapped, destroy it. That land's controller may attach this Aura to a land of their choice.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"57f90b30-bcb0-447e-8788-5c5ded187207","name":"Natural Selection","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000192","name":"Generic Vision","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Look at the top five cards of your library. Put one of them into your hand and the rest on top of your library in any order."}"#,
    ].into_iter().enumerate() {
        let compiled = crate::compile_json_line(source, &ruleset)
            .expect("ordered-zone card compiles");
        if index == 0 {
            let entry = &compiled.abilities[1];
            assert_eq!(entry.spec.active_zones, [AbilityZone::Battlefield]);
            assert_eq!(vizier_content_magic::aura_reanimation::enters_tapped(&entry.program), Some(false));
            ruleset.verify(&entry.program).expect("aura return program");
            let rules = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled.clone()], &rules).unwrap();
            assert_eq!(vizier_content_magic::aura_reanimation::linked_sacrifice(
                &catalog, catalog.abilities[1].id), Some(catalog.abilities.last().unwrap().id));
        }
        if index == 2 {
            let ability = compiled.abilities.iter().find(|ability| {
                vizier_content_magic::attached_destroy_damage_program::is_optional_reattachment(
                    &ability.program
                )
            }).expect("Kudzu attachment program");
            assert_eq!(
                ability.spec.trigger.as_ref().expect("attached tap trigger").subject,
                TriggerSubject::AttachedObject
            );
            assert_eq!(
                ability.program.operations.iter().filter_map(|operation| match operation {
                    Operation::ApplyAction { kind, .. } => Some(*kind),
                    _ => None,
                }).collect::<Vec<_>>(),
                [ActionKind::DestroyObjects, ActionKind::ObjectSelection]
            );
            assert!(!ability.program.operations.iter().any(|operation| {
                matches!(operation, Operation::NativeCall { .. })
            }));
        }
    }
    crown_attachment_clause_compiles_renders_and_rejects_near_miss_text();
    let sources = [
        r#"{"oracle_id":"1e381361-7404-4654-bfb4-5ea65f6e4dce","name":"Elkin Bottle","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{3}, {T}: Exile the top card of your library. Until the beginning of your next upkeep, you may play that card.","keywords":[]}"#,
        r#"{"oracle_id":"2c87565b-3902-4b11-b894-6922f66008ba","name":"Giant Trap Door Spider","layout":"normal","mana_cost":"{2}{R}{G}","type_line":"Creature — Spider","oracle_text":"{1}{R}{G}, {T}: Exile this creature and target creature without flying that's attacking you.","keywords":[],"power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"3a05904d-5439-446d-a2a1-1475c9c7371d","name":"Orcish Librarian","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Orc","oracle_text":"{R}, {T}: Look at the top eight cards of your library. Exile four of them at random, then put the rest on top of your library in any order.","keywords":[],"power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"46fbcbdf-73d0-4fa2-8db7-3b19bfc7ac22","name":"Ashen Ghoul","layout":"normal","mana_cost":"{3}{B}","type_line":"Creature — Zombie","oracle_text":"Haste\n{B}: Return this card from your graveyard to the battlefield. Activate only during your upkeep and only if three or more creature cards are above this card.","keywords":["Haste"],"power":"3","toughness":"1"}"#,
    ];
    let cards = sources
        .into_iter()
        .map(|source| crate::compile_json_line(source, &ruleset).expect("ICE card compiles"))
        .collect::<Vec<_>>();

    assert!(
        cards[0].abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::EmitPlayPermission { .. }))
    );
    assert!(cards[1].abilities[0].display.is_some());
    assert!(
        cards[1].abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Simultaneous { maximum: 2, .. }))
    );
    assert!(matches!(
        cards[1].abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::AttackingSourceControllerCreature { ref excluded_keywords }
            if excluded_keywords == &[crate::GrantedKeyword::Flying]
    ));
    assert_eq!(
        cards[2].abilities[0]
            .program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ApplyAction {
                    kind,
                    inputs,
                    continuation_slot: None,
                    ..
                } if *kind == ActionKind::RandomlyExileTopCards && inputs.len() == 5 => Some(*kind),
                _ => None,
            })
            .collect::<Vec<_>>(),
        vec![ActionKind::RandomlyExileTopCards]
    );
    assert!(
        cards[2].abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    ..
                }
            ))
    );
    let ashen_activation = &cards[3].abilities[0];
    assert_eq!(ashen_activation.spec.active_zones, [AbilityZone::Graveyard]);
    let activation = ashen_activation
        .spec
        .activation
        .as_ref()
        .expect("activation");
    assert!(!activation.taps_source);
    assert_eq!(
        activation
            .mana_cost
            .as_ref()
            .expect("activation mana")
            .symbols,
        [crate::ManaSymbol::Kind(crate::ManaKind::Black)]
    );
    assert!(
        ashen_activation
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ResolveRegion {
                    kind: RegionKind::Battlefield,
                    owner: None,
                    ..
                }
            ))
    );
    ruleset
        .verify(&ashen_activation.program)
        .expect("graveyard activation program");
    assert_eq!(
        ashen_activation
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .timing,
        crate::ActivationTiming::during_step(crate::TriggerStep::Upkeep, true)
    );
    assert_eq!(
        ashen_activation
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .conditions,
        [crate::ActivationCondition {
            value: crate::ActivationConditionValue::CreatureCardsAboveSource,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 3,
        }]
    );

    let ruleset = crate::ruleset_for_cards(&ruleset, &cards).expect("ICE card ruleset");
    let catalog = crate::build_catalog(cards, &ruleset).expect("ICE catalog");
    let text_renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
    for card in &catalog.cards {
        let output = text_renderer.render_card(card.id);
        assert!(output.is_complete(), "{:?}: {:?}", card.id, output.errors);
    }
    assert_eq!(
        text_renderer
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("Elkin Bottle rules text"),
        "{3}, {T}: Exile the top card of your library. Until the beginning of your next upkeep, you may play that card."
    );
    assert_eq!(
        text_renderer
            .render_card(catalog.cards[2].id)
            .plain_text(&catalog)
            .expect("Orcish Librarian rules text"),
        "{R}, {T}: Look at the top eight cards of your library. Exile four of them at random, then put the rest on top of your library in any order."
    );
    assert_eq!(
        text_renderer
            .render_card(catalog.cards[3].id)
            .plain_text(&catalog)
            .expect("Ashen Ghoul rules text"),
        "Haste\n{B}: Return this card from your graveyard to the battlefield. Activate only during your upkeep and only if three or more creature cards are above this card."
    );
}

fn target_library_reorder_inspects_before_reordering() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(
        r#"{"oracle_id":"57f90b30-bcb0-447e-8788-5c5ded187207","name":"Natural Selection","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
        &ruleset,
    )
    .expect("target-library reorder");
    let actions = compiled.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            Operation::ApplyAction { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert!(actions.windows(2).any(|actions| {
        actions == [ActionKind::InspectLibraryTop, ActionKind::ReorderRegionTop]
    }));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked target-library reorder ruleset");
    crate::build_catalog(vec![compiled], &linked).expect("target-library reorder catalog");

    let activated = crate::compile_json_line(
        r#"{"oracle_id":"42cffe5d-6e6b-4ac4-b539-36a7b3bc9a65","name":"Elemental Augury","layout":"normal","mana_cost":"{U}{B}{R}","type_line":"Enchantment","oracle_text":"{3}: Look at the top three cards of target player's library, then put them back in any order."}"#,
        &ruleset,
    )
    .expect("activated target-library reorder");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&activated))
        .expect("linked activated target-library reorder ruleset");
    crate::build_catalog(vec![activated], &linked)
        .expect("activated target-library reorder catalog");
}

#[test]
fn ordered_graveyard_return_publishes_a_source_relative_condition_program() {
    let source = r#"{"oracle_id":"c358b9e2-524c-434b-b3fa-74d2aa6d1df7","name":"Any Graveyard Returner","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Spirit","oracle_text":"Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.","keywords":["Haste"],"power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(
        source,
        &crate::default_ruleset().expect("ordered-zone ruleset"),
    )
    .expect("ordered graveyard return");
    let ability = &compiled.abilities[0];
    assert_eq!(ability.spec.active_zones, [AbilityZone::Graveyard]);
    let trigger = ability.spec.trigger.as_ref().expect("upkeep trigger");
    assert_eq!(trigger.step, Some(crate::TriggerStep::Upkeep));
    let condition = ability
        .condition_program
        .as_ref()
        .expect("typed trigger condition");
    let ruleset = crate::default_ruleset().expect("ruleset");
    ruleset
        .verify(condition)
        .expect("trigger condition program");
    ruleset
        .verify(&ability.program)
        .expect("trigger resolution program");
    assert_eq!(condition.kind, ProgramKind::TriggerCondition);
    assert!(matches!(condition.operations.as_slice(),
        [Operation::ConstInt { out: card_types, value },
         Operation::Query { out: count, kind: QueryKind::ObjectsAboveSourceByCardTypeCount, inputs },
         Operation::ConstInt { out: minimum, value: 3 },
         Operation::CompareInt { out: holds, left, right, comparison: IntegerComparison::GreaterThanOrEqual },
         Operation::If { condition: result, .. }]
        if *value == i64::from(PermanentType::Creature.runtime_bit())
            && inputs == &[condition.parameters[0], *card_types]
            && left == count && right == minimum && result == holds));
    let resolution = &compiled.abilities[0].program;
    assert!(resolution.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::MayMoveObject,
            ..
        }
    )));
    assert!(
        !resolution
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::NativeCall { .. }))
    );
}

fn crown_attachment_clause_compiles_renders_and_rejects_near_miss_text() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000191","name":"Generic Aura Relocator","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{4}, {T}: Attach target Aura attached to a creature to another creature."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("Aura relocation");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: crate::TargetSpecPredicate::PermanentAttachedToTypes { .. },
            ..
        }]
    ));
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        choice.predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(
        ability.program,
        vizier_content_magic::aura_reattachment::program()
    );

    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    let text = rendered.plain_text(&catalog).expect("rules text");
    assert_eq!(
        text,
        "{4}, {T}: Attach target Aura attached to a creature to another creature."
    );

    let near_miss = source.replace("another creature", "another artifact");
    assert_eq!(
        crate::audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
        crate::CoverageStatus::Unsupported
    );
}

fn assert_attached_library_shuffle() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Enchant creature\n{2}{U}: Shuffle enchanted creature into its owner's library.",
        "Enchantment — Aura",
    );
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
        .expect("attached shuffle activation");
    assert!(ability.uses_attached_object);
    let program = &ability.program;
    crate::default_ruleset()
        .expect("ruleset")
        .verify(program)
        .expect("attached library IR");
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::Owner,
                ..
            },
            Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Library,
                owner: Some(_),
                ..
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            },
            Operation::Return,
        ]
    ));
}
