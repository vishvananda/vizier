pub(crate) fn corrupted_conditions_compile_render_and_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, text) in [
        "Corrupted — As long as an opponent has three or more poison counters, this creature has double strike.",
        "Flying\nCorrupted — As long as an opponent has three or more poison counters, this creature has deathtouch and lifelink.",
        "Corrupted — This spell costs {2} less to cast if an opponent has three or more poison counters.\nDraw two cards.",
        "Corrupted — When this creature enters, sacrifice a creature unless an opponent has three or more poison counters.",
        "Corrupted — As long as an opponent has four or more poison counters, this creature has trample.",
        "As long as an opponent has three or more poison counters, this creature has flying.",
    ].iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 4700 + index),
            "name": format!("Generic Poison Threshold Subject {index}"), "layout": "normal",
            "mana_cost": "{2}{U}", "type_line": if index == 2 { "Sorcery" } else { "Creature — Beast" },
            "oracle_text": text, "power": if index == 2 { None } else { Some("2") },
            "toughness": if index == 2 { None } else { Some("3") },
            "keywords": if index == 1 { vec!["Flying", "Corrupted"] } else { vec!["Corrupted"] }
        }).to_string();
        let card = crate::compile_json_line(&source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).unwrap();
        if text.starts_with("As long as an opponent") {
            assert_eq!(rendered, format!("Corrupted — {text}"));
        } else {
            assert_eq!(rendered, *text);
        }
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(decoded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
    }
}
