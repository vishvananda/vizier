use crate::{ReminderPolicy, RulesTextRenderer};

fn render_land_entry_damage(source: &str) -> String {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("compile");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("render")
}

pub(crate) fn named_land_damage_source_keeps_its_card_name() {
    let generic = r#"{"oracle_id":"00000000-0000-4000-8000-000000000849","name":"Any Land Punisher","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Horror","oracle_text":"Whenever a land enters, Any Land Punisher deals 2 damage to that land's controller.","power":"2","toughness":"2"}"#;
    assert_eq!(
        render_land_entry_damage(generic),
        "Whenever a land enters, Any Land Punisher deals 2 damage to that land's controller."
    );
    let canonical = r#"{"oracle_id":"0e412b68-9179-4094-960a-95692428855b","name":"Zo-Zu the Punisher","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Legendary Creature — Goblin Warrior","oracle_text":"Whenever a land enters, Zo-Zu deals 2 damage to that land's controller.","power":"2","toughness":"2"}"#;
    assert_eq!(
        render_land_entry_damage(canonical),
        "Whenever a land enters, Zo-Zu deals 2 damage to that land's controller."
    );
}
