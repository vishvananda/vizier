pub(super) fn assigned_aura_catalogs_render() {
    let rows = serde_json::json!([
        {
            "oracle_id": "ada3c285-3449-4037-8b44-42e128456a65",
            "name": "Genju of the Cedars",
            "layout": "normal",
            "mana_cost": "{G}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant Forest\n{2}: Enchanted Forest becomes a 4/4 green Spirit creature until end of turn. It's still a land.\nWhen enchanted Forest is put into a graveyard, you may return this card from your graveyard to your hand."
        },
        {
            "oracle_id": "c546747a-1935-4c59-a45f-cad7da41fe38",
            "name": "Genju of the Falls",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant Island\n{2}: Enchanted Island becomes a 3/2 blue Spirit creature with flying until end of turn. It's still a land.\nWhen enchanted Island is put into a graveyard, you may return this card from your graveyard to your hand."
        },
        {
            "oracle_id": "c040882e-48ba-469e-9fc6-02e8b68dd58c",
            "name": "Genju of the Spires",
            "layout": "normal",
            "mana_cost": "{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant Mountain\n{2}: Enchanted Mountain becomes a 6/1 red Spirit creature until end of turn. It's still a land.\nWhen enchanted Mountain is put into a graveyard, you may return this card from your graveyard to your hand."
        },
        {
            "oracle_id": "f034137e-c19f-48af-a2f2-f767bf87a275",
            "name": "Draconic Destiny",
            "layout": "normal",
            "mana_cost": "{1}{R}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1 and has flying, haste, and \"{1}: This creature gets +1/+0 until end of turn.\" It's a Dragon in addition to its other types.\nWhen enchanted creature dies, return this card to its owner's hand."
        }
    ]);
    let ruleset = crate::default_ruleset().expect("ruleset");
    let cards: Vec<_> = rows
        .as_array()
        .expect("assigned Aura rows")
        .iter()
        .map(|row| {
            crate::compile_oracle_fixture(&row.to_string(), &ruleset).expect("assigned Aura Oracle")
        })
        .collect();
    let evidence = crate::draft_evidence(&cards).expect("Aura artifact evidence");
    let source = rows
        .as_array()
        .unwrap()
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("Aura artifact");
    let loaded = crate::load_cardpack(&bytes).expect("Aura artifact reload");
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let catalog = crate::compile_catalog(
        &ruleset,
        cards,
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .expect("assigned Aura catalog compiles with complete rules text")
    .catalog;
    let renderer = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None);
    for card in &catalog.cards {
        let report = renderer.render_card(card.id);
        assert!(report.is_complete(), "{}: {report:?}", card.oracle_id);
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["oracle_id"].as_str() == Some(card.oracle_id.as_str()))
            .unwrap();
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            row["oracle_text"].as_str().unwrap()
        );
        let mut generic = row.clone();
        generic["name"] = "Generic Attachment Contract".into();
        let compiled = crate::compile_oracle_fixture(&generic.to_string(), &ruleset).unwrap();
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
    }
}

pub(super) fn attached_source_return_refuses_changed_contracts() {
    for (enchant, text) in [
        (
            "Forest",
            "When enchanted Forest is put into a graveyard, you may return this card from your graveyard to your hand.",
        ),
        (
            "creature",
            "When enchanted creature dies, return this card to its owner's hand.",
        ),
    ] {
        let row = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f186", "name": "Generic Bound Source Return",
            "layout": "normal", "mana_cost": "{0}", "type_line": "Enchantment — Aura",
            "oracle_text": format!("Enchant {enchant}\n{text}"),
        }).to_string();
        let card = crate::compile_oracle_fixture(&row, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&row, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        for mutant in 0..5 {
            let mut catalog = loaded.catalog.clone();
            let ability = catalog
                .abilities
                .iter_mut()
                .find(|a| a.trigger.is_some())
                .unwrap();
            match mutant {
                0 => ability.trigger.as_mut().unwrap().captures.clear(),
                1 => ability.trigger.as_mut().unwrap().subject = crate::TriggerSubject::Any,
                2 => {
                    ability.trigger.as_mut().unwrap().controller_scope =
                        crate::TriggerControllerScope::SourceController;
                }
                3 => {
                    if !ability
                        .traits
                        .remove(&crate::AbilityTrait::OptionalResolution)
                    {
                        ability
                            .traits
                            .insert(crate::AbilityTrait::OptionalResolution);
                    }
                }
                4 => {
                    let id = ability.programs.resolution.unwrap();
                    let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
                    program.operations.pop();
                }
                _ => unreachable!(),
            }
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(!report.is_complete(), "mutant {mutant} for {enchant}");
        }
    }
}

pub(super) fn attached_characteristics_render_from_typed_values() {
    let text = "Enchant creature\nEnchanted creature gets +2/+3 and has vigilance, trample, and \"{2}: This creature gets +0/+2 until end of turn.\" It's a Treefolk in addition to its other types.";
    let row = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f187", "name": "Generic Granted Characteristic Aura",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Enchantment — Aura", "oracle_text": text,
    }).to_string();
    let card = crate::compile_oracle_fixture(&row, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&row, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{report:?}");
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}

pub(super) fn attached_animation_refuses_extra_operations() {
    let row = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f188", "name": "Generic Attached Animation",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant Island\n{2}: Enchanted Island becomes a 3/2 blue Spirit creature with flying until end of turn. It's still a land.",
    }).to_string();
    let card = crate::compile_oracle_fixture(&row, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let loaded =
        crate::load_cardpack(&crate::compile_oracle_fixture_artifact(&row, &evidence).unwrap())
            .unwrap();
    for extra in [false, true] {
        let mut catalog = loaded.catalog.clone();
        let ability = catalog
            .abilities
            .iter()
            .find(|a| a.kind == crate::AbilityKind::Activated)
            .unwrap();
        let program = &mut catalog.programs
            [usize::try_from(ability.programs.resolution.unwrap().index()).unwrap()];
        if extra {
            program.operations.insert(
                0,
                vizier_rules::Operation::ConstInt {
                    out: vizier_rules::Register::new(100, vizier_rules::ValueType::Int),
                    value: 7,
                },
            );
        } else {
            program.operations.pop();
        }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            !report.is_complete(),
            "unrecognized operation or missing return must fail closed"
        );
    }
}
