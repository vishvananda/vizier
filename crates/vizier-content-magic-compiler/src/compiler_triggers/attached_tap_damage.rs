#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attached_creature_tap_damage_targets_its_controller_and_renders() {
        let text = "Enchant creature\nWhenever enchanted creature becomes tapped, this Aura deals 3 damage to that creature's controller.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f713",
            "name": "Generic Creature Tap Aura",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile Aura");
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        let catalog = pack.catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
    }
}
