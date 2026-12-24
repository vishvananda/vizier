//! An enchanted creature can trigger fixed damage to a chosen target when it attacks.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn extra_arms_oracle_compiles_and_renders_the_attack_trigger() {
        let source = serde_json::json!({
            "oracle_id": "1470f614-88eb-4d3c-bc4f-270dfb512b6c",
            "name": "Extra Arms",
            "layout": "normal",
            "mana_cost": "{4}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature attacks, it deals 2 damage to any target.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_oracle_fixture(&source, &rules).expect("Extra Arms Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Extra Arms ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Extra Arms catalog");
        crate::catalog_ability_shapes(&catalog).expect("Extra Arms ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered Extra Arms"),
            "Enchant creature\nWhenever enchanted creature attacks, it deals 2 damage to any target."
        );
    }
}
