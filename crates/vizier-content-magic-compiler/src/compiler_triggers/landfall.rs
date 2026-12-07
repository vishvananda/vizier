//! Fixtures for Landfall abilities.

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn assert_landfall_contract() {
        landfall_oracle_with_defender_compiles();
        optional_landfall_oracle_renders_choice_and_amount();
    }

    fn landfall_oracle_with_defender_compiles() {
        let source = r#"{"oracle_id":"20faefbd-059c-4aae-81e3-31683bf9f7bf","name":"Jaddi Offshoot","layout":"normal","mana_cost":"{G}","type_line":"Creature — Plant","oracle_text":"Defender\nLandfall — Whenever a land you control enters, you gain 1 life.","power":"0","toughness":"3","keywords":["Defender","Landfall"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("landfall with defender");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("rendered");
        assert_eq!(
            rendered,
            "Defender\nLandfall — Whenever a land you control enters, you gain 1 life."
        );
    }

    fn optional_landfall_oracle_renders_choice_and_amount() {
        let source = r#"{"oracle_id":"f19f28e5-9cad-4398-b2d4-9e7fefb23cb4","name":"Grazing Gladehart","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Antelope","oracle_text":"Landfall — Whenever a land you control enters, you may gain 2 life.","power":"2","toughness":"2","keywords":["Landfall"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("optional landfall");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered"),
            "Landfall — Whenever a land you control enters, you may gain 2 life."
        );
    }
}
