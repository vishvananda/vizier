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
        let ability = &compiled.abilities[0];
        vizier_rules::verify(&ability.program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(ability.display.is_some());
        assert!(matches!(ability.program.parameters.as_slice(),
            [amount] if amount.value_type == vizier_rules::ValueType::Int));
        let keyword = vizier_rules::ObjectPredicate::Keyword(1);
        let expected_keyword = match constraint {
            KeywordConstraint::Required(_) => keyword,
            KeywordConstraint::Excluded(_) => vizier_rules::ObjectPredicate::Not(Box::new(keyword)),
        };
        let predicates = ability.selection_conjuncts();
        assert!(
            predicates.contains(&vizier_rules::ObjectPredicate::CardTypes(
                PermanentType::Creature.runtime_bit()
            ))
        );
        assert!(predicates.contains(&expected_keyword));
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
                        // One batch holds the loop over the creatures and the
                        // loop over the players.
                        let creatures = operations.iter().find_map(|operation| match operation {
                            vizier_rules::Operation::ForEach { maximum, .. } => Some(*maximum),
                            _ => None,
                        });
                        assert!(creatures.is_some_and(|bound| {
                            *maximum >= bound + vizier_rules::MAXIMUM_BOUNDED_ITEMS
                        }));
                        Some(operations)
                    }
                    _ => None,
                })
                .flatten()
                .filter(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ForEach { operations, .. }
                        if operations.iter().any(|op| matches!(op,
                            vizier_rules::Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::Damage, ..
                            }))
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
    let source = r#"{"oracle_id":"e503a4f2-a785-4e7a-89a7-a9b24fb98831","name":"Ifh-Bíff Efreet","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Creature — Efreet","oracle_text":"Flying\n{G}: This creature deals 1 damage to each creature with flying and each player. Any player may activate this ability.","keywords":["Flying"],"power":"3","toughness":"3"}"#;
    let node = crate::compile_oracle_fixture(source, &ruleset).expect("any-player mass damage");
    assert!(node.abilities.iter().any(|a| a.display.is_some()
        && a.spec.activation.as_ref().is_some_and(|act| act.authority == crate::ActivationAuthority::AnyPlayer)
        && a.program.operations.iter().any(|op| matches!(op, vizier_rules::Operation::Simultaneous { operations, .. } if operations.len() == 2))));
    let ability = node
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.activation.as_ref().is_some_and(|activation| {
                activation.authority == crate::ActivationAuthority::AnyPlayer
            })
        })
        .expect("activated ability");
    assert!(
        ability
            .selection_conjuncts()
            .contains(&vizier_rules::ObjectPredicate::CardTypes(
                PermanentType::Creature.runtime_bit()
            ))
    );
    assert!(
        ability
            .selection_conjuncts()
            .contains(&vizier_rules::ObjectPredicate::Keyword(1))
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 1, .. }))
    );
}

#[test]
fn attacking_creature_mass_damage_uses_the_combat_selector() {
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000309","name":"Any Sandstorm","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Any Sandstorm deals 1 damage to each attacking creature."}"#,
        &ruleset,
    )
    .expect("attacking-creature damage");

    let damage_to_each = |ability: &crate::CompiledAbility| {
        ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Simultaneous { operations, .. }
                    if matches!(operations.as_slice(), [vizier_rules::Operation::ForEach { operations, .. }]
                        if operations.iter().any(|operation| matches!(
                            operation,
                            vizier_rules::Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::Damage,
                                ..
                            }
                        )))
            )
        })
    };
    let creature = vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.selection_conjuncts(),
        [creature.clone(), vizier_rules::ObjectPredicate::Attacking]
    );
    assert!(damage_to_each(ability));
    let pyroclasm = crate::compile_oracle_fixture(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000310","name":"Pyroclasm","layout":"normal","mana_cost":"{1}{R}","type_line":"Sorcery","oracle_text":"Pyroclasm deals 2 damage to each creature."}"#,
        &ruleset,
    )
    .expect("creature-only mass damage");
    let ability = &pyroclasm.abilities[0];
    assert_eq!(ability.selection_conjuncts(), [creature]);
    assert!(damage_to_each(ability));
    assert_drk_damage_cards_compile_to_shared_typed_effects();
}

fn assert_drk_damage_cards_compile_to_shared_typed_effects() {
    let ruleset = default_ruleset().expect("ruleset");
    let fire_source: crate::CardSource = serde_json::from_str(
        r#"{"oracle_id":"b1f857c5-cd22-4a4e-8039-1e7eeb3754d8","name":"Fire and Brimstone","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Instant","oracle_text":"Fire and Brimstone deals 4 damage to target player who attacked this turn and 4 damage to you."}"#,
    ).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, fire) = compiler.compile_with_path(&fire_source, &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{fire:?}");
    let fire = fire.expect("Fire and Brimstone");
    assert_eq!(
        fire.abilities[0].spec.targets[0].predicate,
        TargetSpecPredicate::PlayerAttackedThisTurn
    );
    assert!(fire.abilities[0].program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::Simultaneous { operations, .. }
            if operations.iter().filter(|op| matches!(op, vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Damage, .. })).count() == 2)));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&fire)).unwrap();
    let catalog = crate::build_catalog(vec![fire], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let source = r#"{"oracle_id":"b3119f27-45fd-4411-8a09-5f8d3cd8d927","name":"Eternal Flame","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Eternal Flame deals X damage to target opponent or planeswalker and half X damage, rounded up, to you, where X is the number of Mountains you control."}"#;
    let current = crate::compile_oracle_fixture(source, &ruleset).unwrap();
    let node = &current.abilities[0];
    assert!(node.display.is_some());
    let operations = &node.program.operations;
    assert_eq!(
        node.spec.targets[0].predicate,
        TargetSpecPredicate::OpponentPlayerOrPlaneswalker
    );
    assert!(operations.iter().any(|op| matches!(op, vizier_rules::Operation::ConstSubtype { value, .. } if value == "Mountain")));
    assert!(operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::CheckedDivide {
            rounding: vizier_rules::IntegerDivisionRounding::Ceiling,
            ..
        }
    )));
    assert!(operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::Simultaneous { maximum: 2, operations }
        if matches!(operations.as_slice(), [
            vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Damage, inputs: first },
            vizier_rules::Operation::ProposeEvent { kind: vizier_rules::ProposalKind::Damage, inputs: second },
        ] if first[0] != second[0] && first[1] != second[1])
    )));
    assert_eq!(node.spec.targets[0].minimum, 1);
    assert_eq!(node.spec.targets[0].maximum, 1);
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
            assert_eq!(
                vizier_content_magic::chosen_damage_division(&compiled.abilities[0].program),
                Some((
                    1,
                    crate::NumberExpr::Variable(crate::NumberVariable::ChosenX)
                ))
            );
        } else {
            assert_eq!(spec.targets[0].minimum, 1);
            assert_eq!(spec.targets[0].maximum, 1);
            let expected = if index == 1 { 7 } else { 5 };
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(op,
                vizier_rules::Operation::ConstInt { value, .. } if *value == expected))
            );
            assert!(
                compiled.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        vizier_rules::Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::Damage,
                            ..
                        }
                    ))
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
