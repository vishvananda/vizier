pub(super) fn mark_of_sakiko_oracle_compiles_and_renders() {
    for symbol in ["W", "U", "B", "R", "G", "C"] {
        let text = format!(
            "Enchant creature\nEnchanted creature has \"Whenever this creature deals combat damage to a player, add that much {{{symbol}}}. Until end of turn, you don't lose this mana as steps and phases end.\""
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000932",
            "name": "Generic Turn Lived Mana Aura",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(&source, &ruleset).expect("turn-lived mana");
        let evidence = crate::draft_evidence(&[card]).expect("evidence");
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
            .unwrap_or_else(|error| panic!("{error:#?}"));
        let loaded = crate::load_cardpack(&artifact).expect("cardpack");
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
    }
}
