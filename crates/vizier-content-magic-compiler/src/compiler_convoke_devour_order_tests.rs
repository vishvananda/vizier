use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn devour_does_not_hide_source_order_of_intrinsic_keywords() {
    let reminder_text = "Convoke (Your creatures can help cast this spell. Each creature you tap while casting this spell pays for {1} or one mana of that creature's color.)\nFlying\nDevour 2 (As this creature enters, you may sacrifice any number of creatures. It enters with twice that many +1/+1 counters on it.)";
    let ruleset = default_ruleset().expect("ruleset");
    for (oracle_text, expected) in [
        (reminder_text, "Convoke, Flying\nDevour 2"),
        ("Flying\nDevour 2\nConvoke", "Flying\nDevour 2\nConvoke"),
        ("Devour 2\nConvoke\nFlying", "Devour 2\nConvoke, Flying"),
        ("Convoke\nDevour 2\nFlying", "Convoke\nDevour 2\nFlying"),
    ] {
        // Metadata order deliberately differs from the printed clause order.
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000c053",
            "name": "Generic Convoke Devour Creature",
            "layout": "normal",
            "mana_cost": "{4}{B}{B}",
            "type_line": "Creature — Demon",
            "oracle_text": oracle_text,
            "power": "3",
            "toughness": "3",
            "keywords": ["Flying", "Devour", "Convoke"],
        });
        let compiled = compile_json_line(&source.to_string(), &ruleset).expect("card compiles");
        let card_ruleset =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("card ruleset");
        let catalog = build_catalog(vec![compiled], &card_ruleset).expect("catalog");
        let renderer = RulesTextRenderer::new(&catalog, ReminderPolicy::None);
        let card = &catalog.cards[0];
        let report = renderer.render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);

        let face = catalog.face(card.default_face).expect("face");
        let current = renderer.render_current(card.name, &face.abilities, &face.keywords, &[]);
        assert!(current.errors.is_empty(), "{:?}", current.errors);
        assert_eq!(
            current.plain_text(&catalog).expect("current text"),
            expected
        );
    }
}
