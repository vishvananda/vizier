#[cfg(test)]
pub(crate) mod roundtrip_tests {
    pub(crate) fn attached_zone_draw_contracts_round_trip_and_render() {
        for text in [
            "Enchant permanent\nEnchanted permanent has hexproof.\nWhen enchanted permanent leaves the battlefield, if it was historic, draw two cards.",
            "Enchant creature\nAll creatures attack enchanted creature's controller each combat if able.\nWhen enchanted creature dies, draw a card.",
        ] {
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000f905",
                "name":"Generic Departure Aura", "layout":"normal",
                "mana_cost":"{U}", "type_line":"Enchantment — Aura",
                "oracle_text":text, "keywords":["Enchant"]
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let ruleset = crate::default_ruleset().expect("ruleset");
            let compiled = crate::compile_json_line(&source, &ruleset).expect("Aura");
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        }
    }
}
