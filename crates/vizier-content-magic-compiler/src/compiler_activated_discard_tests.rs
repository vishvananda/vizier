fn chosen_land_discard_damage_compiles_with_lki_query_and_any_player_authority() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Generic Land Discard Damage","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"World Enchantment","oracle_text":"Discard a card: If the discarded card was a land card, this enchantment deals 2 damage to target player or planeswalker. Any player may activate this ability."}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("chosen discard damage");
    let ability = &compiled.abilities[0];
    assert_eq!(
        ability.spec.additional_costs,
        vec![AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardChosenCard
        )]
    );
    assert_eq!(
        ability
            .spec
            .activation
            .as_ref()
            .expect("activation")
            .authority,
        crate::ActivationAuthority::AnyPlayer
    );
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Conditional {
            condition: EffectCondition::AdditionalCostObjectHasPermanentType(PermanentType::Land),
            effect,
            otherwise: None,
        }] if matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (),
            amount: NumberExpr::Constant(2),
            recipient: EffectRecipient::Target,
        }))
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::ObjectsInSetByCardType,
            ..
        }
    )));
}
