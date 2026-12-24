#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attached_combat_opponent_keyword_compiles_and_renders() {
        let oracle = "Whenever enchanted creature blocks or becomes blocked by a creature, the other creature gains first strike until end of turn.";
        let source = format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-000000005401","name":"Generic Combat Aura","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\n{oracle}"}}"#
        );
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::from_str(&source).expect("card source");
        let card = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile(&source, &ruleset)
            .expect("generic combat Aura");

        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("valid ability shapes");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.errors.is_empty(),
            "render errors: {:#?}",
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            format!("Enchant creature\n{oracle}")
        );
    }
}
