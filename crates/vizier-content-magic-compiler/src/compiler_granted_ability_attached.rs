#[cfg(test)]
pub(crate) mod tests {
    fn assert_rendered(card: crate::CompiledCard, expected: &str) {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
    }

    pub(crate) fn parses_activated_ability_granted_to_enchanted_creature() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\nEnchanted creature has \"{1}{W}, {T}: You gain 3 life.\"",
            "Enchantment — Aura",
        );
        assert_rendered(
            card,
            "Enchant creature\nEnchanted creature has \"{1}{W}, {T}: You gain 3 life.\"",
        );
    }

    pub(crate) fn parses_upkeep_discard_trigger_granted_to_enchanted_creature() {
        let source = r#"{"oracle_id":"20b8911e-6701-485c-ac62-2b3cc79ec288","name":"Coral Net","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{U}","oracle_text":"Enchant green or white creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you discard a card.\"","keywords":["Enchant"]}"#;
        let card =
            crate::compiler::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
                .expect("Coral Net");
        assert_rendered(
            card,
            "Enchant green or white creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you discard a card.\"",
        );
    }
    // The body is two ordinary instructions, which the rules text renderer
    // does not read. Its structure is asserted by the attachment owner tests.
    pub(crate) fn enchanted_artifact_or_land_grants_the_typed_target_player_activation() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant artifact or land\nEnchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\"",
            "Enchantment — Aura",
        );
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        crate::build_catalog(vec![card], &linked).expect("catalog");
    }
}
