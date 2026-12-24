use super::*;

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000396","name":"Generic Mana Ward","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant enchantment\nAt the beginning of the upkeep of enchanted enchantment's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way."}"#;

#[test]
fn variable_payment_renders_the_damage_and_prevention_terms() {
    let ruleset = default_ruleset().unwrap();
    for amount in [2, 5] {
        let source = SOURCE.replace("deals 2 damage", &format!("deals {amount} damage"));
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        let source: CardSource = serde_json::from_str(&source).unwrap();
        assert_eq!(source.oracle_text.as_ref(), Some(&text));
    }
}
