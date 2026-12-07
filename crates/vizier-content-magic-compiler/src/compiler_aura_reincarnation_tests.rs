pub(crate) const DEATH: &str = "When enchanted creature dies, that creature's controller chooses a creature that this card could enchant. If the player does, return this card to the battlefield under your control attached to that creature. If they don't, return this card to the battlefield under your control as a non-Aura enchantment. It loses \"enchant creature\" and gains \"At the beginning of that player's upkeep, this enchantment deals 1 damage to that player.\"";

pub(crate) fn assert_contract() {
    let rules = crate::default_ruleset().unwrap();
    for (name, damage) in [
        ("Generic Reincarnating Aura", 1),
        ("Different Returning Curse", 3),
    ] {
        let death = DEATH.replace("deals 1 damage", &format!("deals {damage} damage"));
        let text = format!(
            "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, put a -0/-1 counter on that creature.\n{death}"
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000cd05", "name": name, "layout": "normal",
            "mana_cost": "{2}{B}{B}", "type_line": "Enchantment — Aura", "oracle_text": text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &rules).expect("reincarnating Aura");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        crate::catalog_ability_shapes(&catalog).expect("reincarnation typed decode");
        let evidence =
            crate::draft_evidence(&[crate::compile_oracle_fixture(&source, &rules).unwrap()])
                .unwrap();
        crate::compile_oracle_fixture_artifact(&source, &evidence)
            .expect("serialized typed program");
    }
}
