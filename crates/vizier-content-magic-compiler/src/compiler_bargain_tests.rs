pub(crate) fn bargain_condition_and_discount_use_typed_owners() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (index, text) in [
        "Bargain\nThis spell costs {2} less to cast if it's bargained.\nTrample\nWhen this creature enters, you gain 3 life.",
        "Bargain\nWhen this creature enters, if it was bargained, draw a card.",
        "Bargain\nWhen this creature enters, if it was bargained, you gain 3 life.",
        "Bargain\nWhen this creature enters, if it was bargained, each opponent loses 3 life and you gain 3 life.",
        "Bargain\nWhen this creature enters, if it was bargained, exile target artifact or enchantment an opponent controls.",
    ].iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 0xba160 + index),
            "name": format!("Generic Bargain Subject {index}"), "layout": "normal",
            "mana_cost": "{3}{G}", "type_line": "Creature — Bear",
            "oracle_text": text, "power": "3", "toughness": "4",
            "keywords": if text.contains("Trample") { vec!["Trample"] } else { vec![] }
        }).to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).expect("bargain compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{text}: {:?}; programs: {:?}", rendered.errors, catalog.programs);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), *text);
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compiled");
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).expect("encode");
        assert_eq!(crate::load_cardpack(&bytes).expect("decode").catalog, catalog);
    }
}
