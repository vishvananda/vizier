pub(super) fn compiles_and_renders_minimus_treasure_transformation() {
    assert_eq!(crate::characteristic_subtype_tag("Treasure"), Some(18));
    assert_eq!(crate::characteristic_subtype_name(18), Some("Treasure"));
    assert_eq!(crate::characteristic_subtype_name(30), Some("Ooze"));
    assert_eq!(crate::characteristic_subtype_name(33), Some("Symbiote"));
    assert_eq!(crate::characteristic_subtype_name(34), Some("Elk"));
    assert_eq!(crate::characteristic_subtype_name(999_999), None);
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c903",
        "name": "Generic Minimus Treasure Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "mana_cost": "{2}{W}",
        "keywords": ["Enchant"],
        "oracle_text": "Enchant nonland permanent\nEnchanted permanent is a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color,\" and it loses all other abilities. (If it was a creature, it's no longer a creature.)"
    }).to_string();
    crate::compiler::assert_packet_artifact_round_trip(&source);
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules).expect("Treasure transformation");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Enchant nonland permanent\nEnchanted permanent is a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color,\" and it loses all other abilities."
    );
}
