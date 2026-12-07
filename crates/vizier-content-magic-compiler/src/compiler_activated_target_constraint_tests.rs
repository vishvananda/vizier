#[test]
fn activated_target_constraints_and_chosen_x_cardinality_are_generic() {
    crate::compiler_ice_tests::ice_elvish_healer_reaches_typed_conditional_prevention_compiler();
    crate::compiler_ice_tests::assert_pit_trap_destroy_contract_keeps_attacking_flying_exclusions_and_no_regeneration();
    let ruleset = default_ruleset().expect("ruleset");
    let candelabra = r#"{"oracle_id":"00000000-0000-4000-8000-000000000306","name":"Generic Candelabra","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{X}, {T}: Untap X target lands."}"#;
    let grapeshot = r#"{"oracle_id":"00000000-0000-4000-8000-000000000307","name":"Generic Sky Catapult","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"{T}: This creature deals 1 damage to target creature with flying.","power":"2","toughness":"3"}"#;
    let snow_fortress = r#"{"oracle_id":"7709ed84-ed71-4dd2-b002-b257418dd79e","name":"Snow Fortress","layout":"normal","mana_cost":"{5}","type_line":"Artifact Creature — Wall","oracle_text":"Defender (This creature can't attack.)\n{1}: This creature gets +1/+0 until end of turn.\n{1}: This creature gets +0/+1 until end of turn.\n{3}: This creature deals 1 damage to target creature without flying that's attacking you.","power":"0","toughness":"4","keywords":["Defender"]}"#;
    let obelisk = r#"{"oracle_id":"00000000-0000-4000-8000-000000000308","name":"Generic Undoing Stone","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{6}, {T}: Return target permanent you both own and control to your hand."}"#;

    let candelabra = crate::compile_oracle_fixture(candelabra, &ruleset).expect("chosen-X target untap");
    assert!(matches!(
        &candelabra.abilities[0].ast,
        AbilityAst::ActivatedEffects { targets, effects, .. }
            if matches!(targets.as_slice(), [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::ExactlyChosenX,
                minimum: 0,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                predicate: TargetSpecPredicate::PermanentTypes(types),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }] if types == &[PermanentType::Land])
            && matches!(effects.as_slice(), [EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Target,
            }])
    ));
    assert!(
        candelabra.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: vizier_rules::SelectorKind::LegalTargets,
                        ..
                    }
                )
            })
    );

    let grapeshot = crate::compile_oracle_fixture(grapeshot, &ruleset).expect("keyword-constrained damage");
    assert!(matches!(
        &grapeshot.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            required_keywords,
            ..
        } if required_types == &[PermanentType::Creature]
            && required_keywords == &[GrantedKeyword::Flying]
    ));
    let snow_fortress = crate::compile_oracle_fixture(snow_fortress, &ruleset).expect("Snow Fortress");
    assert!(matches!(
        &snow_fortress.abilities[2].spec.targets[0].predicate,
        TargetSpecPredicate::AttackingSourceControllerCreature { excluded_keywords }
            if excluded_keywords == &[GrantedKeyword::Flying]
    ));

    let mercenaries = crate::compile_oracle_fixture(
        r#"{"oracle_id":"9d96671c-7a98-48ec-b479-bc451e18264d","name":"Mercenaries","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Mercenary","oracle_text":"{3}: The next time this creature would deal damage to you this turn, prevent that damage. Any player may activate this ability.","power":"3","toughness":"3"}"#,
        &ruleset,
    )
    .expect("source-bound prevention");
    assert!(matches!(
        &mercenaries.abilities[0].ast,
        AbilityAst::ActivatedEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                source: crate::DamageSourceSpec::Source,
                ..
            })])
    ));
    assert!(
        mercenaries.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::ConstInt { value, .. }
                        if *value == vizier_rules::ChosenSourceFilterKind::Source.runtime_tag()
                )
            })
    );

    let obelisk = crate::compile_oracle_fixture(obelisk, &ruleset).expect("owned controlled permanent return");
    assert!(matches!(
        &obelisk.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            controller: crate::TargetSpecControllerRelation::SourceController,
            owner: crate::TargetSpecOwnerRelation::SourceController,
            nontoken: false,
            ..
        } if required_types.is_empty()
    ));
    for near_miss in [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000309","name":"Generic Candelabra","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{2}, {T}: Untap X target lands."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000310","name":"Generic Sky Catapult","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"{T}: This creature deals 1 damage to target creature with horsemanships.","power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000311","name":"Generic Undoing Stone","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{6}, {T}: Return target permanent you own or control to your hand."}"#,
    ] {
        assert!(crate::compile_oracle_fixture(near_miss, &ruleset).is_err());
    }

    let brown = crate::compile_oracle_fixture(
        &activation_cost_source(
            "{1}{G}, {T}",
            "Counter target activated ability from an artifact source.",
            901,
        ),
        &ruleset,
    )
    .expect("artifact-source activated-ability target");
    assert!(matches!(
        brown.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::ActivatedAbilityFromSourceTypes(ref types)
            if types == &[PermanentType::Artifact]
    ));
    let enchantment_counter = crate::compile_oracle_fixture(
        &activation_cost_source("{3}{U}{U}", "Counter target enchantment spell.", 902),
        &ruleset,
    )
    .expect("enchantment spell target");
    assert!(matches!(
        enchantment_counter.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::SpellType(PermanentType::Enchantment)
    ));
    let colored_regeneration = crate::compile_oracle_fixture(
        &activation_cost_source(
            "{B}{B}{R}, {T}",
            "Regenerate target black or green creature.",
            903,
        ),
        &ruleset,
    )
    .expect("colored regeneration target");
    assert!(matches!(
        colored_regeneration.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PermanentTypeColors { ref card_types, ref colors }
            if card_types == &[crate::PermanentType::Creature]
                && colors == &[crate::ManaColor::Black, crate::ManaColor::Green]
    ));
    let library_reorder = crate::compile_oracle_fixture(
        &activation_cost_source(
            "{3}",
            "Look at the top three cards of target player's library, then put them back in any order.",
            904,
        ),
        &ruleset,
    )
    .expect("activated library reorder");
    assert!(matches!(
        library_reorder.abilities[0].spec.effects.as_slice(),
        [EffectSpec::ReorderRegionTop {
            count: 3,
            destination: None,
        }]
    ));

    let sentinel = include_str!("../../../fixtures/cards/sets/LEG/candidates.jsonl")
        .lines()
        .find(|line| line.contains("c30e8efb-d097-4388-8d5c-1037ccc29fba"))
        .expect("printed Sentinel source");
    let sentinel = crate::compile_oracle_fixture(sentinel, &ruleset).expect("Sentinel");
    assert!(matches!(
        sentinel.abilities[0].spec.targets.as_slice(),
        [target]
            if target.predicate == crate::TargetSpecPredicate::CreatureBlockingOrBlockedBySource
    ));

    let ring = crate::compile_oracle_fixture(
        r#"{"oracle_id":"468a8c2e-0cc2-4108-809d-42ca1eb25ff2","name":"Ring of Immortals","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{3}, {T}: Counter target instant or Aura spell that targets a permanent you control."}"#,
        &ruleset,
    )
    .expect("Ring of Immortals");
    assert!(matches!(
        ring.abilities[0].spec.targets.as_slice(),
        [target]
            if target.predicate
                == crate::TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent {
                    card_types: vec!["instant".to_owned()],
                    aura: true,
                }
    ));
    let card_ruleset =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&ring)).expect("Ring ruleset");
    let catalog = crate::build_catalog(vec![ring], &card_ruleset).expect("Ring catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Ring rules text"),
        "{3}, {T}: Counter target instant or Aura spell that targets a permanent you control."
    );
}
