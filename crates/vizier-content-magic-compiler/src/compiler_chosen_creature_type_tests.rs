use crate::{build_catalog, compile_json_line, default_ruleset, ruleset_for_cards};

pub(crate) fn chosen_creature_type_compiles_and_roundtrips_cost_variants() {
    assert_attached_type_choice_roundtrips();
    for (index, cost) in ["{1}", "{U}", "{2}{U}", "{1}, {T}"].iter().enumerate() {
        let text = format!(
            "{cost}: This creature becomes the creature type of your choice until end of turn."
        );
        let source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012}", 10200 + index),
            "name": "Generic Type Shifter", "layout": "normal", "mana_cost": "{2}{U}",
            "type_line": "Artifact Creature — Illusion Wizard", "oracle_text": text, "power": "2", "toughness": "3"}).to_string();
        let base = default_ruleset().unwrap();
        let card = compile_json_line(&source, &base).unwrap();
        assert_eq!(
            card.abilities[0].program,
            vizier_content_magic::chosen_creature_type::resolution()
        );
        base.verify(&card.abilities[0].program).unwrap();
        base.verify(&vizier_content_magic::chosen_creature_type::contribution())
            .unwrap();
        let rules = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &rules).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let compiled = compile_json_line(&source, &base).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

fn assert_attached_type_choice_roundtrips() {
    let text = "Enchant creature\n{1}: Enchanted creature becomes the creature type of your choice until end of turn.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000010300", "name": "Generic Type Aura",
        "layout": "normal", "mana_cost": "{1}{U}", "type_line": "Enchantment — Aura", "oracle_text": text
    }).to_string();
    let rules = default_ruleset().unwrap();
    let card = compile_json_line(&source, &rules).unwrap();
    assert_eq!(
        card.abilities[1].program,
        vizier_content_magic::chosen_creature_type::attached_resolution()
    );
    rules.verify(&card.abilities[1].program).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None);
    let report = rendered.render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}
