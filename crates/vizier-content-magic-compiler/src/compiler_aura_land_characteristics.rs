#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn coalition_flag_compiles_and_renders_its_flagbearer_target_requirement() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000926","name":"Generic Flagbearer Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("Flagbearer Aura");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature you control\nEnchanted creature is a Flagbearer.\nWhile an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."
        );
    }
}

#[cfg(test)]
pub(crate) mod roundtrip_tests {
    pub(crate) fn attached_land_and_monarch_cards_compile_and_roundtrip() {
        let ruleset = crate::default_ruleset().unwrap();
        for (index, text) in [
            "Enchant land\nEnchanted land is a 3/3 black Ooze creature. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.",
            "Enchant land\nEnchanted land is a 4/2 red Beast creature with trample. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.",
            "Enchant creature\nWhen this Aura enters, you become the monarch.\nThe monarch controls enchanted creature.\nEnchanted creature attacks each combat if able and can't attack you.",
        ].into_iter().enumerate() {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 9370 + index),
                "name": "Generic Attached Characteristics", "layout": "normal",
                "mana_cost": "{0}", "type_line": "Enchantment — Aura",
                "oracle_text": text, "keywords": ["Enchant"],
            }).to_string();
            let compiled = crate::compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
