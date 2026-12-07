#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn compiles_attached_stats_with_a_granted_activated_keyword_ability() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000901",
            "name": "Generic Mantle Test",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{1}{W}",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +2/+2 and has \"{1}, Sacrifice a permanent: This creature gains flying until end of turn.\""
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("Aura compiles");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }

    pub(crate) fn rejects_an_attached_activated_ability_with_unsupported_text() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Generic Mantle Test","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +2/+2 and has \"{1}: This creature does something until end of turn.\""}"#;
        assert!(crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).is_err());
    }
}
