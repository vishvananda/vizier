pub(super) fn enchanted_combat_double_life_roundtrips() {
    let text = "Enchant creature\nEnchanted creature gets +3/+3.\nWhenever enchanted creature deals combat damage to a player, double its controller's life total.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000933",
        "name": "Generic Combat Life Aura", "layout": "normal",
        "mana_cost": "{3}{W}{W}{W}", "type_line": "Enchantment — Aura", "oracle_text": text,
    })
    .to_string();
    let rules = crate::default_ruleset().unwrap();
    let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&artifact).unwrap();
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}
