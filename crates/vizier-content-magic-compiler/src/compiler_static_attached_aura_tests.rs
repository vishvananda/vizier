pub(crate) fn assert_support() {
    attached_aura_artifacts_and_text_round_trip();
}

fn attached_aura_artifacts_and_text_round_trip() {
    let ruleset = crate::default_ruleset().unwrap();
    for (enchant, clause) in [
        (
            "creature",
            "Enchanted creature has base power and toughness 9/10 and has indestructible.",
        ),
        (
            "creature",
            "Enchanted creature can block only creatures with flying.",
        ),
        ("creature", "Enchanted creature has ward {2}."),
        (
            "Mountain",
            "Enchanted Mountain is a 7/7 red Giant creature with haste. It's still a land.",
        ),
        (
            "Island",
            "Enchanted Island is a 3/4 green Treefolk creature with haste. It's still a land.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a32",
            "name": "Generic Attached Static Aura", "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": format!("Enchant {enchant}\n{clause}")
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{clause}: {:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, format!("Enchant {enchant}\n{clause}"));
    }
}
