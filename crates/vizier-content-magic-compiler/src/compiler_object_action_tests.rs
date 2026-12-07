#[test]
fn activated_target_tap_compiles_from_reusable_primitives() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000109","name":"Any Manipulator","layout":"normal","type_line":"Artifact","oracle_text":"{1}, {T}: Tap target artifact, creature, or land."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target tap activation");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if activation.taps_source
            && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.len() == 1)
            && matches!(effects.as_slice(), [crate::EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::Target,
            }])
            && matches!(targets.as_slice(), [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::PermanentTypes(permanent_types),
                ..
            }] if permanent_types
                == &[PermanentType::Artifact, PermanentType::Creature, PermanentType::Land]
            )
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000010a","name":"Any Door Opener","layout":"normal","mana_cost":"{R}","type_line":"Creature — Human Rogue","oracle_text":"{R}: Tap target Wall.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target subtype tap activation");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if !activation.taps_source
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::PermanentSubtype(subtype),
                    ..
                }] if subtype == "Wall")
                && matches!(effects.as_slice(), [crate::EffectSpec::SetTapped {
                    tapped: true,
                    recipient: crate::EffectRecipient::Target,
                }])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    let near_miss = source.replace("target Wall.", "target Wall card.");
    assert_eq!(
        audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );
    assert!(matches!(
        compiled.abilities[0].program.parameters.as_slice(),
        [parameter] if parameter.value_type == vizier_rules::ValueType::Target
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: true, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SetObjectTapped,
                continuation_slot: None,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000110","name":"Any Druid","layout":"normal","type_line":"Creature — Human Druid","oracle_text":"{T}: Untap target land.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target untap activation");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.is_empty())
                && matches!(effects.as_slice(), [crate::EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Target,
                }])
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::PermanentTypes(permanent_types),
                    ..
                }] if permanent_types == &[PermanentType::Land])
    ));
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: false, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SetObjectTapped,
                continuation_slot: None,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000011b","name":"Any Saddlebags","layout":"normal","type_line":"Artifact","oracle_text":"{3}, {T}: Untap target creature."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target creature untap activation");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if activation.taps_source
                && matches!(effects.as_slice(), [crate::EffectSpec::SetTapped {
                    tapped: false,
                    recipient: crate::EffectRecipient::Target,
                }])
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::PermanentTypes(permanent_types),
                    ..
                }] if permanent_types == &[PermanentType::Creature])
    ));
    let near_miss = source.replace("target creature.", "target creature or player.");
    assert_eq!(
        audit_oracle_fixtures(&near_miss, &ruleset).cards[0].status,
        CoverageStatus::Unsupported
    );

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000111","name":"Any Assassin","layout":"normal","type_line":"Creature — Human Assassin","oracle_text":"{T}: Destroy target tapped creature.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("conditional destroy activation");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols.is_empty())
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::TappedCreature,
                    ..
                }])
                && matches!(effects.as_slice(), [crate::EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::Target,
                    regeneration_allowed: true,
                }])
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000112","name":"Any Paladin","layout":"normal","type_line":"Creature — Human Knight","oracle_text":"{W}{W}, {T}: Destroy target black permanent.","power":"3","toughness":"3"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("colored permanent destroy");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { targets, effects, .. }
            if matches!(targets.as_slice(), [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::PermanentColor(ManaColor::Black),
                ..
            }]) && matches!(effects.as_slice(), [crate::EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::Target,
                regeneration_allowed: true,
            }])
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000113","name":"Any Demolitionist","layout":"normal","type_line":"Creature — Dwarf","oracle_text":"{T}: Destroy target Wall.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("subtype permanent destroy");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { targets, effects, .. }
            if matches!(targets.as_slice(), [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::PermanentSubtype(subtype),
                ..
            }] if subtype == "Wall") && matches!(effects.as_slice(), [crate::EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::Target,
                regeneration_allowed: true,
            }])
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000114","name":"Any Grip","layout":"normal","type_line":"Enchantment","oracle_text":"{B}{B}: Counter target green spell."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("colored spell counter");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { activation, targets, effects, .. }
            if !activation.taps_source
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::SpellColor(ManaColor::Green),
                    ..
                }])
                && effects == &[crate::EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
    ));

    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000115","name":"Any Shaman","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Cleric","oracle_text":"{1}{U}{U}, Sacrifice a creature: Counter target creature spell.","power":"1","toughness":"1"}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("typed spell counter");
    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::ActivatedEffects { additional_costs, targets, effects, .. }
            if matches!(additional_costs.as_slice(), [crate::AdditionalCostSpec::Sacrifice(
                crate::TargetSpecPredicate::PermanentTypes(types),
            )] if types == &[crate::PermanentType::Creature])
                && matches!(targets.as_slice(), [crate::TargetSpec {
                    predicate: crate::TargetSpecPredicate::SpellType(
                        crate::PermanentType::Creature,
                    ),
                    ..
                }])
                && effects == &[crate::EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
    ));
}

#[test]
fn tapped_entry_and_activated_mass_destruction_compile_as_typed_operations() {
    crate::compiler_entry_tapped_life_tests::conditional_tapped_entry_lowers_and_renders_for_arbitrary_thresholds();
    crate::compiler_entry_tapped_life_tests::conditional_tapped_land_with_dual_mana_clause_compiles(
    );
    let ruleset = default_ruleset().expect("ruleset");
    let card = r#"{"oracle_id":"00000000-0000-0000-0000-000000000237","name":"Any Disk","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\n{1}, {T}: Destroy all artifacts, creatures, and enchantments."}"#;
    let compiled = crate::compile_oracle_fixture(card, &ruleset).expect("Disk family");
    assert_eq!(compiled.abilities.len(), 2);
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::EntersTapped)
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SetObjectTapped,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
    assert!(matches!(
        &compiled.abilities[1].ast,
        AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.taps_source && matches!(effects.as_slice(), [crate::EffectSpec::DestroyAll {
                selector: PermanentSelector::CardTypes(types),
                regeneration_allowed: true,
            }] if types.as_slice() == [
                PermanentType::Artifact,
                PermanentType::Creature,
                PermanentType::Enchantment,
            ])
    ));
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DestroyObjects,
                        ..
                    }
                )
            })
    );
    assert!(
        compiled.abilities[1]
            .program
            .operations
            .iter()
            .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
    );
}
