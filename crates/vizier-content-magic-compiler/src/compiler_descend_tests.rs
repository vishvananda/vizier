pub(crate) fn descend_static_variants_compile_render_and_round_trip() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, text) in [
        "Descend 4 — This creature gets +3/+0 as long as there are four or more permanent cards in your graveyard.",
        "Descend 4 — This creature has flying as long as there are four or more permanent cards in your graveyard.",
        "Descend 4 — As long as there are four or more permanent cards in your graveyard, this creature gets +1/+1 and has lifelink.",
        "Descend 8 — This creature gets +2/+2 as long as there are eight or more permanent cards in your graveyard.",
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 7000 + index),
            "name": "Generic Descend Subject", "layout": "normal", "mana_cost": "{1}{G}",
            "type_line": "Creature — Beast", "oracle_text": text,
            "keywords": ["Descend"], "power": "2", "toughness": "2"
        }).to_string();
        let card = crate::compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(card.abilities.len(), 1, "ability words are not intrinsic keywords");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
