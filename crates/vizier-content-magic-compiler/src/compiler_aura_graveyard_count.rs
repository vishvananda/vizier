#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn enchanted_creature_loses_power_per_card_in_its_aura_controllers_graveyard() {
        let oracle = "Enchant creature\nEnchanted creature gets -X/-0, where X is the number of cards in your graveyard.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000001",
            "name": "Generic Graveyard Power Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compiler::compile_oracle_fixture(&source.to_string(), &ruleset)
            .expect("Aura clause compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered text"),
            oracle
        );
    }
}
