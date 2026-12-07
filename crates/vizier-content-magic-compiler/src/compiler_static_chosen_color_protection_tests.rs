pub(super) fn compiles_and_renders_floating_shield_chosen_color_protection() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f101",
        "name": "Generic Floating Shield",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "mana_cost": "{W}",
        "keywords": ["Enchant"],
        "oracle_text": "Enchant creature\nAs this Aura enters, choose a color.\nEnchanted creature has protection from the chosen color. This effect doesn't remove this Aura.\nSacrifice this Aura: Target creature gains protection from the chosen color until end of turn."
    })
    .to_string();
    crate::compiler::assert_packet_artifact_round_trip(&source);
    let rules = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(&source, &rules).expect("chosen-color protection");
    assert_eq!(
        compiled.abilities[3].program,
        vizier_content_magic::chosen_color_protection::resolution()
    );
    let mut malformed = vizier_content_magic::chosen_color_protection::contribution();
    malformed.operations.pop();
    assert!(crate::decode_static_operation(&malformed).is_err());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Enchant creature\nAs this Aura enters, choose a color.\nEnchanted creature has protection from the chosen color. This effect doesn't remove this Aura.\nSacrifice this Aura: Target creature gains protection from the chosen color until end of turn."
    );
}
