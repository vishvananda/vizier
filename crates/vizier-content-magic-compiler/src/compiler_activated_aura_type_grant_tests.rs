pub(super) fn compiles_attached_and_shared_creature_type_keyword_grant() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c905",
        "name": "Generic Ascension Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "mana_cost": "{1}{U}",
        "keywords": ["Enchant"],
        "oracle_text": "Enchant creature\nEnchanted creature has flying.\nSacrifice this Aura: Enchanted creature and other creatures that share a creature type with it gain flying until end of turn."
    })
    .to_string();
    crate::compiler::assert_packet_artifact_round_trip(&source);
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules).expect("shared type grant");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Enchant creature\nEnchanted creature has flying.\nSacrifice this Aura: Enchanted creature and other creatures that share a creature type with it gain flying until end of turn."
    );
}
