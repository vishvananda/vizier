#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn combines_attached_pump_keyword_and_additive_subtype() {
        let text = "Enchant creature\nEnchanted creature gets +1/+1, has menace, and is a Symbiote in addition to its other types.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000a46",
            "name": "Generic Enchant Fixture",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{2}",
            "oracle_text": text,
            "keywords": ["Enchant"],
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .expect("attached characteristics compile");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
    }
}
