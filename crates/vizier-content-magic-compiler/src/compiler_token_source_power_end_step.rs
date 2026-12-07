#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn elemental_mastery_oracle_text_compiles_and_renders() {
        let source = serde_json::json!({
            "oracle_id": "4234f07e-583f-40db-8b47-7e16c7316e19",
            "name": "Elemental Mastery",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature has \"{T}: Create X 1/1 red Elemental creature tokens with haste, where X is this creature's power. Exile them at the beginning of the next end step.\"",
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|failure| {
            panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
        });
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
