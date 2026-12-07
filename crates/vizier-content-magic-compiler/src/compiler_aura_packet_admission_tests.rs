pub(crate) fn attached_creature_count_and_human_keyword_are_catalog_admissible() {
    let source = serde_json::json!({
        "oracle_id": "553b9606-0519-4b85-b6ae-acc126e537e1",
        "name": "Hope Against Hope",
        "layout": "normal",
        "mana_cost": "{2}{W}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1 for each creature you control.\nAs long as enchanted creature is a Human, it has first strike.",
        "keywords": ["Enchant"],
    });
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_json_line(&source.to_string(), &ruleset)
        .expect("generic attached creature count Aura");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog)
        .unwrap_or_else(|error| panic!("{error:?}; abilities: {:#?}", catalog.abilities));
    crate::validate_rules_text_coverage(&catalog)
        .unwrap_or_else(|error| panic!("rules text coverage: {error:#?}"));
}

pub(crate) fn aura_mechanics_round_trip_through_cardpack_and_rules_text() {
    for (index, text) in [
        "Enchant noncommander creature\nYou control enchanted creature.\nEnchanted creature gets +2/+2 and can't be blocked unless it's attacking its owner or a permanent its owner controls.",
        "Enchant creature\nEnchanted creature gets +1/+1 for each creature you control.\nAs long as enchanted creature is a Human, it has first strike.",
        "Enchant creature\nEnchanted creature loses flying.\nWhenever enchanted creature blocks or becomes blocked by a creature, the other creature gains first strike until end of turn.",
        "Enchant land\nAs this Aura enters, choose a color.\nEnchanted land is the chosen color.\nWhenever enchanted land is tapped for mana, its controller adds an additional one mana of the chosen color.",
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 600 + index),
            "name": format!("Generic Aura Mechanic {index}"), "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": text,
        }).to_string();
        let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:#?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, text);
    }
}
