#[test]
fn assert_halls_of_mist_compiles_last_turn_attack_restriction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"57d7deaf-ee08-49ab-b239-1c77a1f65225","name":"Halls of Mist","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nCreatures that attacked during their controller's last turn can't attack.","keywords":["Cumulative upkeep"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Halls of Mist");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticSelectedPermanentEffects { .. }]
            )
        })
        .expect("last-turn static ability");
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::CantAttackIfAttackedDuringControllersLastTurn)
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("Halls of Mist ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("Halls of Mist catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("Halls rules text"),
        "Cumulative upkeep {1}\nCreatures that attacked during their controller's last turn can't attack."
    );
}

fn assert_brand_of_ill_omen_compiles_attached_controller_spell_restriction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"947bd180-ee95-4db4-b5d9-432428018eb8","name":"Brand of Ill Omen","layout":"normal","mana_cost":"{3}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nCumulative upkeep {R} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nEnchanted creature's controller can't cast creature spells.","keywords":["Enchant","Cumulative upkeep"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("Brand of Ill Omen");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
        })
        .expect("attached casting restriction");
    assert_eq!(
        crate::decode_static_operation(&ability.program),
        Ok(StaticOperation::CantCastSpellsWithPermanentType(
            PermanentType::Creature,
        ))
    );
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("Brand ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("Brand catalog");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        rendered.plain_text(&catalog).expect("Brand rules text"),
        "Enchant creature\nCumulative upkeep {R}\nEnchanted creature's controller can't cast creature spells."
    );
}

#[test]
fn global_keyword_removal_rejects_invalid_program_kind_and_operand() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source = r#"{"oracle_id":"8ddf93fe-980b-4dc4-b56f-6a2ee50100a6","name":"Gravity Sphere","layout":"normal","mana_cost":"{2}{R}","type_line":"World Enchantment","oracle_text":"All creatures lose flying."}"#;
    let compiled = crate::compile_json_line(source, &ruleset).expect("Gravity Sphere");
    let removal = &compiled.abilities[0].program;
    let decode = vizier_content_magic::decode_static_global_keyword_removal;
    assert_eq!(decode(removal), Some(GrantedKeyword::Flying));

    let mut invalid = removal.clone();
    invalid.kind = vizier_rules::ProgramKind::Resolution;
    assert_eq!(decode(&invalid), None);

    let mut invalid = removal.clone();
    let vizier_rules::Operation::ConstInt { value, .. } = &mut invalid.operations[0] else {
        panic!("constant keyword");
    };
    *value = i64::MAX;
    assert_eq!(decode(&invalid), None);
}
