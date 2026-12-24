#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn generic_attached_artifact_aura_compiles_and_renders_both_triggers() {
        let oracle = "Enchant artifact\nAt the beginning of your end step, this Aura deals 2 damage to enchanted artifact's controller.\nWhen enchanted artifact is put into a graveyard, create a 2/2 red Gremlin creature token.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000002",
            "name": "Generic Artifact Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
            .expect("generic artifact Aura compiles");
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
