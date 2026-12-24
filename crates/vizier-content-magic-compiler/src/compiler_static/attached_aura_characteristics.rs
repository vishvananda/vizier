#[cfg(test)]
pub(super) mod tests {
    pub(crate) fn assert_contract() {
        compiles_ghoulflesh_oracle_to_its_typed_aura_effect();
        compiles_grounded_as_attachment_scoped_flying_removal();
    }
    pub(crate) fn compiles_ghoulflesh_oracle_to_its_typed_aura_effect() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let row = serde_json::json!({
            "oracle_id": "640c0424-b862-438f-a527-ff606151040a",
            "name": "Ghoulflesh",
            "layout": "normal",
            "set": "AVR",
            "collector_number": "103",
            "keywords": ["Enchant"],
            "mana_cost": "{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types.",
            "power": null,
            "toughness": null
        });
        let card = crate::compile_json_line(&row.to_string(), &ruleset)
            .expect("normal Ghoulflesh compilation");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked Ghoulflesh ruleset");
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&card)).expect("Ghoulflesh evidence");
        let bytes = crate::compile_cardpack_artifact(&row.to_string(), &evidence)
            .expect("encoded Ghoulflesh cardpack");
        let loaded = crate::load_cardpack(&bytes).expect("decoded Ghoulflesh cardpack");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Ghoulflesh catalog");
        assert_eq!(
            crate::encode_cardpack(&loaded).expect("reencoded cardpack"),
            bytes
        );
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered Ghoulflesh"),
            "Enchant creature\nEnchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types."
        );
    }

    pub(crate) fn compiles_grounded_as_attachment_scoped_flying_removal() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let row = serde_json::json!({
            "oracle_id": "cca3557c-c911-494e-95e7-cebec3442d63",
            "name": "Grounded",
            "layout": "normal",
            "set": "AVR",
            "collector_number": "181",
            "keywords": ["Enchant"],
            "mana_cost": "{1}{G}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature loses flying.",
            "power": null,
            "toughness": null
        });
        let card = crate::compile_json_line(&row.to_string(), &ruleset)
            .unwrap_or_else(|error| panic!("Grounded Oracle compilation failed: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked Grounded ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Grounded catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Enchant creature\nEnchanted creature loses flying."
        );
    }
}
