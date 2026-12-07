#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn compiles_and_renders_attached_keyword_with_white_or_black_condition() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f905",
            "name":"Generic Conditional First Strike Aura",
            "layout":"normal",
            "mana_cost":"{2}{R}",
            "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant creature\nEnchanted creature has first strike as long as you control a white or black permanent.",
            "keywords":["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("conditional Aura");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Aura catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Enchant creature\nEnchanted creature has first strike as long as you control a white or black permanent."
        );
    }
}
