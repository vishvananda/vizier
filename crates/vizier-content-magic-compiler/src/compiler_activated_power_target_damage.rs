#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn compiles_and_renders_the_granted_combat_damage_ability() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000998","name":"Generic Combat Ability Aura","layout":"normal","mana_cost":"{3}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target attacking or blocking creature.\"","keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compiler::compile_oracle_fixture(source, &ruleset).expect("Aura compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("rendered rules text");

        assert_eq!(
            rendered,
            "Enchant creature\nEnchanted creature has \"{T}: This creature deals damage equal to its power to target attacking or blocking creature.\""
        );
    }
}
