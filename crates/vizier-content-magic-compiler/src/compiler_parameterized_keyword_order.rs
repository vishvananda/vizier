use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    normalize_oracle_for_comparison, ruleset_for_cards,
};

pub(crate) fn assert_costed_keyword_preserves_printed_order() {
    assert_costed_actions_keep_source_metadata_slots();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1c",
        "name": "Test Wall",
        "layout": "normal",
        "mana_cost": "{1}{W}",
        "type_line": "Creature — Wall",
        "oracle_text": "Defender (This creature can't attack.)\nFirst strike\nCycling {2} ({2}, Discard this card: Draw a card.)",
        "power": "1",
        "toughness": "3",
        "keywords": ["First strike", "Defender", "Cycling"]
    });
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = compile_json_line(&source.to_string(), &ruleset).expect("source compiles");
    assert_eq!(
        compiled.card.keywords,
        ["Defender", "First strike", "Cycling"]
    );
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let rendered = report.plain_text(&catalog).expect("rules text");
    let source_keywords: Vec<String> =
        serde_json::from_value(source["keywords"].clone()).expect("keywords");
    let oracle = source["oracle_text"].as_str().expect("Oracle text");
    assert_eq!(rendered, "Defender, First strike\nCycling {2}");
    assert_eq!(
        normalize_oracle_for_comparison(&rendered, &source_keywords).expect("rendered"),
        normalize_oracle_for_comparison(oracle, &source_keywords).expect("Oracle text"),
    );
}

fn assert_costed_actions_keep_source_metadata_slots() {
    // Costed abilities are separate sentences. Moving their catalog metadata
    // ahead of keyword actions needlessly changes published artifact bytes.
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-0000-0000-000000000f1d",
        "name": "Generic Cycling Miller",
        "layout": "normal",
        "mana_cost": "{1}{U}",
        "type_line": "Sorcery",
        "oracle_text": "Target player mills five cards.\nCycling {U} ({U}, Discard this card: Draw a card.)",
        "keywords": ["Mill", "Cycling"]
    });
    let normalized =
        crate::normalize(serde_json::from_value(source).expect("source")).expect("normalize");
    assert_eq!(normalized.keywords, ["Mill", "Cycling"]);
}
