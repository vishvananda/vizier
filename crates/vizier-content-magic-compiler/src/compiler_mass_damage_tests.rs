#[test]
fn mass_damage_compiles_amount_and_keyword_filter_without_card_dispatch() {
    targeted_damage_roundtrip_preserves_opponent_domain_and_chosen_division();
    crate::compiler_each_opponent_damage::tests::lowers_opponent_filter_with_simultaneous_damage();
    crate::compiler_each_opponent_damage::tests::oracle_spell_and_activation_compile();
    let ruleset = default_ruleset().expect("ruleset");
    for (index, name, qualifier, constraint) in [
        (
            1,
            "Ground Wave",
            "without flying",
            KeywordConstraint::Excluded(GrantedKeyword::Flying),
        ),
        (
            2,
            "Sky Wave",
            "with flying",
            KeywordConstraint::Required(GrantedKeyword::Flying),
        ),
    ] {
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-0000-0000-0000000002{index:02}","name":"{name}","layout":"normal","mana_cost":"{{X}}{{R}}","type_line":"Sorcery","oracle_text":"{name} deals X damage to each creature {qualifier} and each player."}}"#
        );
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("mass damage");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if matches!(spell.effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                    amount: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                    permanent_types,
                    keyword,
                    attacking: false,
                    players: true,
                    ..
                })] if permanent_types == &[PermanentType::Creature]
                    && *keyword == Some(constraint))
        ));
        assert!(matches!(
            compiled.abilities[0].program.parameters.as_slice(),
            [amount] if amount.value_type == vizier_rules::ValueType::Int
        ));
        let keyword_selector = match constraint {
            KeywordConstraint::Required(_) => vizier_rules::SelectorKind::ObjectsInSetWithKeyword,
            KeywordConstraint::Excluded(_) => {
                vizier_rules::SelectorKind::ObjectsInSetWithoutKeyword
            }
        };
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::Select { selector, .. }
                        if *selector == keyword_selector
                ))
        );
        assert_eq!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    vizier_rules::Operation::Simultaneous {
                        maximum,
                        operations,
                    } => {
                        assert_eq!(*maximum, 2 * vizier_rules::MAXIMUM_BOUNDED_ITEMS);
                        Some(operations)
                    }
                    _ => None,
                })
                .flatten()
                .filter(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ForEach { operations, .. }
                        if matches!(
                            operations.as_slice(),
                            [vizier_rules::Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::Damage,
                                ..
                            }]
                        )
                ))
                .count(),
            2
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    }
}

#[test]
fn any_player_mass_damage_activation_uses_shared_authority_and_selector() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"e503a4f2-a785-4e7a-89a7-a9b24fb98831","name":"Ifh-Bíff Efreet","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Creature — Efreet","oracle_text":"Flying\n{G}: This creature deals 1 damage to each creature with flying and each player. Any player may activate this ability.","keywords":["Flying"],"power":"3","toughness":"3"}"#,
        &ruleset,
    )
    .expect("any-player mass damage");

    assert!(compiled.abilities.iter().any(|ability| matches!(
        &ability.ast,
        AbilityAst::ActivatedEffects {
            activation,
            effects,
            ..
        } if activation.authority == crate::ActivationAuthority::AnyPlayer
            && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                amount: crate::NumberExpr::Constant(1),
                permanent_types,
                keyword: Some(KeywordConstraint::Required(GrantedKeyword::Flying)),
                attacking: false,
                players: true,
                ..
            })] if permanent_types == &[PermanentType::Creature])
    )));
}

#[test]
fn attacking_creature_mass_damage_uses_the_combat_selector() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000309","name":"Any Sandstorm","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Any Sandstorm deals 1 damage to each attacking creature."}"#,
        &ruleset,
    )
    .expect("attacking-creature damage");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                amount: crate::NumberExpr::Constant(1),
                permanent_types,
                keyword: None,
                attacking: true,
                players: false,
                ..
            })] if permanent_types == &[PermanentType::Creature])
    ));
    assert!(
        compiled.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInSetAttacking,
                        ..
                    }
                )
            })
    );
    let pyroclasm = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000310","name":"Pyroclasm","layout":"normal","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"Pyroclasm deals 2 damage to each creature."}"#,
        &ruleset,
    )
    .expect("creature-only mass damage");
    assert!(matches!(
        &pyroclasm.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if matches!(spell.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
                amount: crate::NumberExpr::Constant(2),
                permanent_types,
                keyword: None,
                attacking: false,
                players: false,
                ..
            })] if permanent_types == &[PermanentType::Creature])
    ));
    assert!(
        pyroclasm.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                        ..
                    }
                )
            })
    );
    assert_drk_damage_cards_compile_to_shared_typed_effects();
}

fn assert_drk_damage_cards_compile_to_shared_typed_effects() {
    let ruleset = default_ruleset().expect("ruleset");
    let fire = crate::compile_oracle_fixture(
        r#"{"oracle_id":"b1f857c5-cd22-4a4e-8039-1e7eeb3754d8","name":"Fire and Brimstone","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Instant","oracle_text":"Fire and Brimstone deals 4 damage to target player who attacked this turn and 4 damage to you."}"#,
        &ruleset,
    )
    .expect("Fire and Brimstone");
    assert!(matches!(
        &fire.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets.as_slice() == [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::PlayerAttackedThisTurn,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
            && matches!(spell.effects.as_slice(), [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (), amount: crate::NumberExpr::Constant(4), recipient: crate::EffectRecipient::Target }),
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (), amount: crate::NumberExpr::Constant(4), recipient: crate::EffectRecipient::AbilityController }),
            ])
    ));

    let flame = crate::compile_oracle_fixture(
        r#"{"oracle_id":"b3119f27-45fd-4411-8a09-5f8d3cd8d927","name":"Eternal Flame","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Eternal Flame deals X damage to target opponent or planeswalker and half X damage, rounded up, to you, where X is the number of Mountains you control."}"#,
        &ruleset,
    )
    .expect("Eternal Flame");
    assert!(matches!(
        &flame.abilities[0].ast,
        AbilityAst::SpellEffects(spell)
            if spell.targets.as_slice() == [crate::TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::OpponentPlayerOrPlaneswalker,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
            && matches!(spell.effects.as_slice(), [
                EffectSpec::ControlledBasicLandDamage {
                    land_type: BasicLandType::Mountain,
                    recipient: crate::EffectRecipient::Target,
                    rounding: None,
                },
                EffectSpec::ControlledBasicLandDamage {
                    land_type: BasicLandType::Mountain,
                    recipient: crate::EffectRecipient::AbilityController,
                    rounding: Some(vizier_rules::IntegerDivisionRounding::Ceiling),
                },
            ])
    ));
}

fn targeted_damage_roundtrip_preserves_opponent_domain_and_chosen_division() {
    let ruleset = default_ruleset().expect("ruleset");
    for (index, suffix, predicate) in [
        (
            0,
            "5 damage to target opponent or planeswalker.",
            TargetSpecPredicate::OpponentPlayerOrPlaneswalker,
        ),
        (
            1,
            "7 damage to target opponent or planeswalker.",
            TargetSpecPredicate::OpponentPlayerOrPlaneswalker,
        ),
        (
            2,
            "5 damage to target player or planeswalker.",
            TargetSpecPredicate::PlayerOrPlaneswalker,
        ),
        (
            3,
            "X damage divided as you choose among any number of targets.",
            TargetSpecPredicate::Any,
        ),
    ] {
        let text = format!("Generic Damage Spell deals {suffix}");
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 9800 + index),
            "name": "Generic Damage Spell", "layout": "normal",
            "mana_cost": "{X}{R}", "type_line": "Sorcery", "oracle_text": text,
        });
        let compiled =
            crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("generic damage");
        let spec = compiled.abilities[0].spec.clone();
        assert_eq!(spec.targets.len(), 1);
        assert_eq!(spec.targets[0].predicate, predicate);
        if index == 3 {
            assert_eq!(spec.targets[0].minimum, 0);
            assert_eq!(spec.targets[0].maximum, vizier_rules::MAXIMUM_BOUNDED_ITEMS);
            assert!(matches!(
                spec.effects.as_slice(),
                [EffectSpec::DividedDamage {
                    amount: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX)
                }]
            ));
        } else {
            assert_eq!(spec.targets[0].minimum, 1);
            assert_eq!(spec.targets[0].maximum, 1);
            let expected = if index == 1 { 7 } else { 5 };
            assert!(
                matches!(spec.effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (),
                amount: crate::NumberExpr::Constant(amount),
                recipient: crate::EffectRecipient::Target,
            })] if *amount == expected)
            );
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
        let rendered_text = rendered.plain_text(&catalog).unwrap();
        assert_eq!(rendered_text, text);
    }
}
