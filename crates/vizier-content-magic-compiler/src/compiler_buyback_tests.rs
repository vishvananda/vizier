fn life_buyback_remains_optional_through_catalog_and_rules_text_roundtrip() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let oracle = "Buyback—Pay 4 life.\nDestroy target nonblack creature. It can't be regenerated.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000bb3",
        "name": "Generic Life Buyback Destruction",
        "layout": "normal",
        "type_line": "Instant",
        "mana_cost": "{2}{B}{B}",
        "oracle_text": oracle,
        "keywords": ["Buyback"]
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let loaded = crate::load_cardpack(&bytes).expect("decode");
    assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    let catalog = &loaded.catalog;
    let buyback = catalog.faces[0].buyback.as_ref().expect("optional buyback");
    assert_eq!(
        buyback.additional_costs,
        [vizier_content_magic::AdditionalCostDefinition::PayLife(
            crate::NumberExpr::Constant(4)
        )]
    );
    assert!(
        catalog
            .abilities
            .iter()
            .all(|ability| ability.additional_costs.is_empty())
    );
    crate::catalog_ability_shapes(catalog).expect("typed destruction");
    let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(catalog).expect("rules text"), oracle);
}

pub(crate) fn buyback_compiles_round_trips_and_renders_without_source_identity() {
    life_buyback_remains_optional_through_catalog_and_rules_text_roundtrip();
    let ruleset = crate::default_ruleset().expect("ruleset");
    for oracle in [
        "Buyback {2}\nScry 3.",
        "Buyback {1}{U}\nYou gain 2 life.",
        "Buyback—Sacrifice a land.\nYou gain 2 life.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000bb1", "name":"Generic Reusable Spell", "layout":"normal", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":oracle, "keywords":["Buyback"]});
        let compiled =
            crate::compile_json_line(&source.to_string(), &ruleset).expect("buyback compile");
        assert!(compiled.card.faces[0].buyback.is_some());
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence)
            .expect("buyback artifact");
        let loaded = crate::load_cardpack(&bytes).expect("buyback decode");
        assert_eq!(
            crate::encode_cardpack(&loaded).expect("buyback encode"),
            bytes
        );
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed effects");
        assert_eq!(catalog, loaded.catalog);
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("text"), oracle);
    }
}

#[test]
fn buyback_and_bestow_catalog_flags_round_trip_independently() {
    crate::compiler_sneak::tests::assert_sneak_regressions();
    convoke_buyback_order_survives_artifact_and_rules_text_roundtrip();
    let ruleset = crate::default_ruleset().unwrap();
    let bestow = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000bc1", "name":"Generic Aura Creature", "layout":"normal", "type_line":"Enchantment Creature — Bird", "mana_cost":"{U}", "power":"1", "toughness":"1", "oracle_text":"Bestow {2}{U}\nFlying", "keywords":["Bestow", "Flying"]}).to_string();
    let buyback = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000bc2", "name":"Generic Returning Spell", "layout":"normal", "type_line":"Instant", "mana_cost":"{U}", "oracle_text":"Buyback {2}\nYou gain 2 life.", "keywords":["Buyback"]}).to_string();
    for lines in [
        vec![bestow.as_str()],
        vec![buyback.as_str()],
        vec![bestow.as_str(), buyback.as_str()],
    ] {
        let cards = lines
            .iter()
            .map(|line| crate::compile_json_line(line, &ruleset).unwrap())
            .collect::<Vec<_>>();
        let expected = cards
            .iter()
            .map(|card| {
                (
                    card.card.faces[0].bestow_cost.is_some(),
                    card.card.faces[0].buyback.is_some(),
                )
            })
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&cards).unwrap();
        let bytes = crate::compile_cardpack_artifact(&lines.join("\n"), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let actual = loaded
            .catalog
            .faces
            .iter()
            .map(|face| (face.bestow_cost.is_some(), face.buyback.is_some()))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

fn convoke_buyback_order_survives_artifact_and_rules_text_roundtrip() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (keywords, oracle) in [
        (
            vec!["Convoke", "Buyback"],
            "Convoke\nBuyback {3}\nCreate a 1/1 green Saproling creature token.",
        ),
        (
            vec!["Buyback"],
            "Buyback {3}\nCreate a 1/1 green Saproling creature token.",
        ),
        (
            vec!["Convoke"],
            "Convoke\nCreate a 1/1 green Saproling creature token.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000bc3",
            "name": "Generic Reusable Convoke Token Spell",
            "layout": "normal",
            "type_line": "Instant",
            "mana_cost": "{1}{G}",
            "oracle_text": oracle,
            "keywords": keywords
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compile");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
        let catalog = &loaded.catalog;
        for policy in [crate::ReminderPolicy::None, crate::ReminderPolicy::Standard] {
            let report =
                crate::RulesTextRenderer::new(catalog, policy).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let text = report.plain_text(catalog).expect("text");
            if policy == crate::ReminderPolicy::None {
                assert_eq!(text, oracle);
            } else if keywords.contains(&"Buyback") && keywords.contains(&"Convoke") {
                assert!(text.starts_with("Convoke\nBuyback {3} ("), "{text}");
            }
        }
    }
}
