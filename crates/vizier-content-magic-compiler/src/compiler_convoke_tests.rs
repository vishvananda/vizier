use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn convoke_compiles_from_plain_reminder_and_compound_oracle_text() {
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_text, keywords) in [
        ("Convoke", r#"["Convoke"]"#),
        (
            "Convoke (Your creatures can help cast this spell. Each creature you tap while casting this spell pays for {1} or one mana of that creature's color.)",
            r#"["Convoke"]"#,
        ),
        ("Convoke\nFlying", r#"["Convoke","Flying"]"#),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c051",
            "name": "Generic Convoke Creature",
            "layout": "normal",
            "mana_cost": "{3}{W}",
            "type_line": "Creature — Human",
            "oracle_text": oracle_text,
            "power": "2",
            "toughness": "2",
            "keywords": serde_json::from_str::<Vec<String>>(keywords).expect("keywords")
        });
        let compiled = compile_json_line(&source.to_string(), &ruleset).expect("convoke compiles");
        assert_eq!(
            compiled.card.keywords.first().map(String::as_str),
            Some("Convoke")
        );
        assert!(compiled.abilities.is_empty());
        let card_ruleset =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("card ruleset");
        let catalog = build_catalog(vec![compiled], &card_ruleset).expect("catalog");
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            if oracle_text.ends_with("Flying") {
                "Convoke, Flying"
            } else {
                "Convoke"
            }
        );
    }
}

pub(crate) fn convoke_metadata_does_not_accept_a_near_miss() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c052","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Human","oracle_text":"Convoke-like","power":"2","toughness":"2","keywords":["Convoke"]}"#;
    assert!(compile_json_line(source, &default_ruleset().expect("ruleset")).is_err());
}
