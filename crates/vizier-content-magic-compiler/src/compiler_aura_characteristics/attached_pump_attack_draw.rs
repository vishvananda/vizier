#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn attached_pump_keyword_and_attack_draw_grant_compile_and_render() {
        let source = r#"{"oracle_id":"b4cf61e5-b2b7-4fb9-addf-db84dec49681","name":"Take Flight","layout":"normal","mana_cost":"{3}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+0 and has flying and \"Whenever this creature attacks, draw a card.\"","keywords":["Enchant"]}"#;
        crate::compiler::assert_packet_artifact_round_trip(source);
        let compiled = crate::compiler::compile_oracle_fixture(
            source,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("Take Flight");
        let linked = crate::ruleset_for_cards(
            &crate::default_ruleset().expect("ruleset"),
            std::slice::from_ref(&compiled),
        )
        .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Take Flight catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Enchant creature\nEnchanted creature gets +1/+0 and has flying and \"Whenever this creature attacks, draw a card.\""
        );
    }
}
