//! Damage received by an enchanted creature can trigger life or damage effects.

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn soul_link_oracle_compiles_as_two_damage_triggers() {
        let source = serde_json::json!({
            "oracle_id": "bb81aa50-49db-4743-85fc-6b4d9ed29bc6",
            "name": "Soul Link",
            "layout": "normal",
            "mana_cost": "{1}{W}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.\nWhenever enchanted creature is dealt damage, you gain that much life.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("Soul Link Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Soul Link ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Soul Link catalog");
        crate::catalog_ability_shapes(&catalog).expect("Soul Link ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered Soul Link"),
            "Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.\nWhenever enchanted creature is dealt damage, you gain that much life."
        );
    }

    pub(crate) fn spiteful_shadows_oracle_compiles_and_renders_received_damage() {
        let source = serde_json::json!({
            "oracle_id": "bc1c2203-4cc6-4131-9d3c-6f3da88b97ce",
            "name": "Spiteful Shadows",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let source: crate::CardSource = serde_json::from_str(&source).unwrap();
        let card = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile(&source, &rules)
            .expect("Spiteful Shadows Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Spiteful Shadows ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Spiteful Shadows catalog");
        crate::catalog_ability_shapes(&catalog).expect("Spiteful Shadows ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered
                .plain_text(&catalog)
                .expect("rendered Spiteful Shadows"),
            "Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller."
        );
    }

    pub(crate) fn binding_agony_uses_received_damage_and_the_subjects_controller() {
        let source = r#"{"oracle_id":"dcd41ed1-4a12-416b-8ba0-51a9c0927ddb","name":"Binding Agony","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature is dealt damage, this Aura deals that much damage to that creature's controller.","colors":["B"],"keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let compiled = crate::compile_json_line(source, &ruleset)
            .expect("Binding Agony compiles from Oracle text");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("link Binding Agony ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature\nWhenever enchanted creature is dealt damage, this Aura deals that much damage to that creature's controller."
        );
    }
}
