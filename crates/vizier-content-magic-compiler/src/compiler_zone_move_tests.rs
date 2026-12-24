#[test]
fn graveyard_returns_compile_to_controller_relative_typed_selectors() {
    crate::compiler_zone_move::assert_owner_library_top_contract();
    crate::compiler_zone_move::assert_bounded_return_contract();
    crate::compiler_zone_move::assert_nonland_return_contract();
    crate::compiler_zone_move::assert_permanent_return_contract();
    crate::compiler_zone_move::two_target_return_compiles_as_one_distinct_group_and_roundtrips();
    assert_tormods_crypt_exiles_a_target_players_graveyard_after_sacrificing();
    let ruleset = default_ruleset().expect("ruleset");
    let creature = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002a","name":"Any Raise Dead","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Return target creature card from your graveyard to your hand."}"#;
    let compiled = crate::compile_oracle_fixture(creature, &ruleset).expect("creature return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Creature]
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Hand,
                    ..
                }
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::ZoneMove,
                    ..
                }
            ))
    );
    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("return program");

    let any = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002b","name":"Any Regrowth","layout":"normal","mana_cost":"{1}{G}","type_line":"Sorcery","oracle_text":"Return target card from your graveyard to your hand."}"#;
    let compiled = crate::compile_oracle_fixture(any, &ruleset).expect("unrestricted return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types.is_empty()
    ));

    let artifact = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002d","name":"Any Reconstruction","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Return target artifact card from your graveyard to your hand."}"#;
    let compiled = crate::compile_oracle_fixture(artifact, &ruleset).expect("artifact return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Artifact]
    ));
    let near_miss = artifact.replace("artifact card", "artifact permanent");
    assert_eq!(
        audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );

    let battlefield = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002c","name":"Any Resurrection","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Sorcery","oracle_text":"Return target creature card from your graveyard to the battlefield."}"#;
    let compiled =
        crate::compile_oracle_fixture(battlefield, &ruleset).expect("battlefield return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Creature]
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Battlefield,
                    ..
                }
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::ZoneMove,
                    ..
                }
            ))
    );
    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("return program");

    let any_graveyard = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002e","name":"Any Rebirth","layout":"normal","mana_cost":"{3}{G}{W}","type_line":"Sorcery","oracle_text":"Put target creature card from a graveyard onto the battlefield under your control."}"#;
    let compiled =
        crate::compile_oracle_fixture(any_graveyard, &ruleset).expect("any graveyard return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
            ..
        } if card_types == &[PermanentType::Creature]
    ));

    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Battlefield,
                    owner: None,
                    ..
                }
            ))
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                vizier_rules::Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::ZoneMove,
                    ..
                }
            ))
    );
    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("any graveyard return program");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("rules text"),
        "Put target creature card from a graveyard onto the battlefield under your control."
    );
    let own_graveyard = any_graveyard.replace(
        "from a graveyard onto the battlefield under your control",
        "from your graveyard onto the battlefield under your control",
    );
    let compiled = crate::compile_oracle_fixture(&own_graveyard, &ruleset)
        .expect("return from the controller's graveyard");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Creature]
    ));
    crate::compiler_resolution_selection::tests::graveyard_reward_compiles_renders_and_rejects_near_miss_text();
    crate::compiler_drk_capability_tests::drk_temporary_object_sets_preserve_global_and_nonwhite_scope();
    crate::compiler_drk_capability_tests::drk_tap_spells_preserve_global_color_and_chosen_x_targets(
    );
    crate::compiler_connive::assert_connive_contract();
    crate::compiler_recruit::tests::recruit_hosts_compile_and_render_without_source_identity();
    crate::compiler_connive_plan::assert_connive_plan_contract();
    activated_source_return_compiles_to_a_typed_source_move();
    activated_targeted_returns_keep_color_controller_and_nonsnow_constraints();
    activated_life_cost_is_preserved_on_source_return();
    crate::compiler_activated_zone_move_cost_tests::
        assert_land_sacrifice_is_preserved_on_source_return();
}

fn activated_source_return_compiles_to_a_typed_source_move() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002e","name":"Any Blinking Spirit","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Spirit","power":"2","toughness":"2","oracle_text":"{0}: Return this creature to its owner's hand."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("source return");
    // Node lowering binds the source and checks that it is still the same
    // object (rule 400.7) before it moves.
    assert!(compiled.abilities[0].spec.targets.is_empty());
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget {
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
                ..
            },
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::Owner,
                ..
            },
            vizier_rules::Operation::ResolveRegion { .. },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
}

fn activated_targeted_returns_keep_color_controller_and_nonsnow_constraints() {
    let ruleset = default_ruleset().expect("ruleset");
    let hound = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002f","name":"Any Snow Hound","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Dog","power":"1","toughness":"1","oracle_text":"{1}, {T}: Return this creature and target green or blue creature you control to their owner's hand."}"#;
    let node = compile_json_line(hound, &ruleset).expect("targeted source return");
    assert!(node.abilities[0].display.is_some());
    let ops = &node.abilities[0].program.operations;
    assert!(ops.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsFromPair,
            maximum: 2,
            ..
        }
    )));
    assert!(
        ops.iter()
            .any(|op| matches!(op, vizier_rules::Operation::Simultaneous { maximum: 2, .. }))
    );
    let compiled = node;
    let crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: vizier_rules::ObjectPredicate::All(atoms),
        inputs,
    } = &compiled.abilities[0].spec.targets[0].predicate
    else {
        panic!("controlled colored creature target");
    };
    assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
    assert!(atoms.contains(&vizier_rules::ObjectPredicate::CardTypes(
        PermanentType::Creature.runtime_bit()
    )));
    assert!(atoms.contains(&vizier_rules::ObjectPredicate::ControlledBy(0)));
    assert!(atoms.iter().any(|atom| matches!(atom,
        vizier_rules::ObjectPredicate::Any(colors)
            if colors.len() == 2
                && colors.contains(&vizier_rules::ObjectPredicate::Colors(crate::ManaColor::Blue.runtime_bit()))
                && colors.contains(&vizier_rules::ObjectPredicate::Colors(crate::ManaColor::Green.runtime_bit()))
    )));
    assert_eq!(atoms.len(), 3);
    assert!(owner_query_in_batch(
        &compiled.abilities[0].program.operations
    ));
    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("return program");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("rules text"),
        "{1}, {T}: Return this creature and target green or blue creature you control to their owner's hand."
    );

    let ground = r#"{"oracle_id":"00000000-0000-0000-0000-000000000030","name":"Any Hallowed Ground","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"{W}{W}: Return target nonsnow land you control to its owner's hand."}"#;
    let compiled = compile_json_line(ground, &ruleset).expect("nonsnow source return");
    let crate::TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate,
        inputs,
    } = &compiled.abilities[0].spec.targets[0].predicate
    else {
        panic!("node target");
    };
    assert_eq!(inputs, &[crate::TargetSpecPredicateInput::Controller]);
    let vizier_rules::ObjectPredicate::All(atoms) = predicate else {
        panic!("conjunction");
    };
    for atom in [
        vizier_rules::ObjectPredicate::CardTypes(PermanentType::Land.runtime_bit()),
        vizier_rules::ObjectPredicate::Not(Box::new(vizier_rules::ObjectPredicate::Supertype(
            crate::Supertype::Snow.runtime_tag(),
        ))),
        vizier_rules::ObjectPredicate::ControlledBy(0),
    ] {
        assert!(atoms.contains(&atom), "{atoms:?}");
    }
    assert_eq!(atoms.len(), 3);
}

fn activated_life_cost_is_preserved_on_source_return() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000031","name":"Any Foul Familiar","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Spirit","power":"3","toughness":"1","oracle_text":"This creature can't block.\n{B}, Pay 1 life: Return this creature to its owner's hand."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("life-paid source return");
    assert!(matches!(
        compiled.abilities[1].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::PayLife(
            crate::NumberExpr::Constant(1)
        )]
    ));
    // Node lowering moves the source with one zone-move proposal.
    assert!(crate::catalog_builder::display::is_node_lowered(
        &compiled.abilities[1]
    ));
    assert!(
        crate::compiler_drk_capability_tests::steps(&compiled.abilities[1]).contains(
            &crate::compiler_drk_capability_tests::Step::Event(
                vizier_rules::ProposalKind::ZoneMove
            )
        )
    );
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&compiled.abilities[0].program),
        Ok(vizier_content_magic::StaticRestriction::CantBlock)
    );
    ruleset
        .verify(&compiled.abilities[0].program)
        .expect("block restriction");
}

fn assert_tormods_crypt_exiles_a_target_players_graveyard_after_sacrificing() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"1573f7f9-672c-421a-b1ac-3d0d8aea59ca","name":"Tormod's Crypt","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Exile target player's graveyard."}"#;
    let compiled = compile_json_line(source, &ruleset).expect("Tormod's Crypt");
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .source_disposition,
        crate::ActivationSourceDisposition::Sacrifice
    );
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::Player
    );
    ruleset
        .verify(&ability.program)
        .expect("graveyard exile program");
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Graveyard,
                owner: Some(_),
                ..
            },
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInRegion,
                ..
            },
            vizier_rules::Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
                ..
            },
            vizier_rules::Operation::Simultaneous { .. },
            vizier_rules::Operation::Return,
        ]
    ));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rules text");
    assert_eq!(
        rendered,
        "{T}, Sacrifice this artifact: Exile target player's graveyard."
    );
}

fn owner_query_in_batch(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::Owner,
            ..
        } => true,
        vizier_rules::Operation::Simultaneous { operations, .. }
        | vizier_rules::Operation::ForEach { operations, .. } => owner_query_in_batch(operations),
        _ => false,
    })
}
