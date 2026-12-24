#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn entry_damage_compiles_and_renders_from_typed_ability() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (index, text) in [
            "When this creature enters, it deals 1 damage to any target.",
            "When this creature enters, it deals 2 damage to target creature.",
            "When this creature enters, it deals 3 damage to you.",
            "When this creature enters, it deals 4 damage to target player or planeswalker.",
            "When this creature enters, it deals 5 damage to target opponent.",
        ]
        .into_iter()
        .enumerate()
        {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", 2700 + index),
                "name": format!("Generic Entry Damager {index}"),
                "layout": "normal", "mana_cost": "{R}", "type_line": "Creature — Goblin",
                "oracle_text": text, "power": "2", "toughness": "2",
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect(text);
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.errors.is_empty(), "{:#?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
