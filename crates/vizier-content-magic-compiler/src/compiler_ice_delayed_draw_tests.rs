fn source(name: &str, oracle_text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000401",
        "name": name,
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Instant",
        "oracle_text": oracle_text,
    })
    .to_string()
}

fn assert_delayed_draw_render(source: &str, expected: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(source, &ruleset).expect("card compiles");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
}

pub(crate) fn assert_ray_of_erasure_compiles_mill_and_delayed_draw() {
    assert_delayed_draw_render(
        &source(
            "Ray of Erasure",
            "Target player mills a card.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        "Target player mills a card.\nDraw a card at the beginning of the next turn's upkeep.",
    );
}

pub(crate) fn assert_infuse_compiles_typed_target_untap_and_delayed_draw() {
    assert_delayed_draw_render(
        &source(
            "Infuse",
            "Untap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        "Untap target artifact, creature, or land.\nDraw a card at the beginning of the next turn's upkeep.",
    );
}
