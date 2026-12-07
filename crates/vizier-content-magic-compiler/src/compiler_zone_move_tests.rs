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
    let compiled = compile_json_line(creature, &ruleset).expect("creature return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::Owner,
                ..
            },
            vizier_rules::Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Hand,
                owner: Some(_),
                ..
            },
            vizier_rules::Operation::ConstInt { value: 0, .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::RelocateObject,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let any = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002b","name":"Any Regrowth","layout":"normal","mana_cost":"{1}{G}","type_line":"Sorcery","oracle_text":"Return target card from your graveyard to your hand."}"#;
    let compiled = compile_json_line(any, &ruleset).expect("unrestricted return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types.is_empty()
    ));

    let artifact = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002d","name":"Any Reconstruction","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Return target artifact card from your graveyard to your hand."}"#;
    let compiled = compile_json_line(artifact, &ruleset).expect("artifact return");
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
    let compiled = compile_json_line(battlefield, &ruleset).expect("battlefield return");
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
                destination: ZoneMoveDestination::SourceControllerBattlefield,
                granted: None,
                optional: false,
                exile_on_departure: false,
            })
        )]
    ));
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
        } if card_types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ResolveRegion {
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
                ..
            },
            vizier_rules::Operation::ConstInt { value: 0, .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ConstInt { value: 0, .. },
            vizier_rules::Operation::ConstInt { value: 0, .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CounteredObjectRelocation,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let any_graveyard = r#"{"oracle_id":"00000000-0000-0000-0000-00000000002e","name":"Any Rebirth","layout":"normal","mana_cost":"{3}{G}{W}","type_line":"Sorcery","oracle_text":"Put target creature card from a graveyard onto the battlefield under your control."}"#;
    let compiled = compile_json_line(any_graveyard, &ruleset).expect("any graveyard return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
            ..
        } if card_types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
                destination: ZoneMoveDestination::SourceControllerBattlefield,
                granted: None,
                optional: false,
                exile_on_departure: false,
            })
        )]
    ));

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
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: ZoneMoveDestination::OwnerHand
            })
        )]
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::Query { .. },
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
    let compiled = compile_json_line(hound, &ruleset).expect("targeted source return");
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_colors,
            controller: crate::TargetSpecControllerRelation::SourceController,
            ..
        } if required_types == &[PermanentType::Creature]
            && required_colors == &[crate::ManaColor::Blue, crate::ManaColor::Green]
    ));
    assert!(matches!(
        compiled.abilities[0].spec.effects.as_slice(),
        [
            crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                crate::TargetMoveSpec {
                    destination: ZoneMoveDestination::OwnerHand,
                    granted: None,
                    optional: false,
                    exile_on_departure: false,
                }
            )),
            crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::OwnerHand
                }
            )),
        ]
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::Query { .. },
            vizier_rules::Operation::ResolveRegion { .. },
            vizier_rules::Operation::Query { .. },
            vizier_rules::Operation::ResolveRegion { .. },
            vizier_rules::Operation::Simultaneous { .. },
            vizier_rules::Operation::Return,
        ]
    ));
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
    assert!(matches!(
        &compiled.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            excluded_supertypes,
            controller: crate::TargetSpecControllerRelation::SourceController,
            ..
        } if required_types == &[PermanentType::Land]
            && excluded_supertypes == &["Snow"]
    ));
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
    assert!(matches!(
        compiled.abilities[1].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(
            crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: ZoneMoveDestination::OwnerHand
            })
        )]
    ));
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
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
                choice: vizier_content_text::effect::ObjectSetChoice::All, selection: crate::MagicMovementSetSelection { selector, object_owner: None }, destination: crate::ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: crate::ZoneMovePlacement::Top,
            } })] if selector.region == vizier_rules::RegionKind::Graveyard
            && selector.region_owner == Some(crate::EffectPlayer::Target)
    ));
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
