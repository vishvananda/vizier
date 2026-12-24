use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn run() {
    let text = "Choose one or both —\n• Put target creature on top of its owner's library.\n• Return target creature to its owner's hand.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004803",
        "name": "Generic Topdeck and Return",
        "layout": "normal",
        "mana_cost": "{5}{U}",
        "type_line": "Sorcery",
        "oracle_text": text,
    })
    .to_string();
    let ruleset = default_ruleset().unwrap();
    let mut compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(
        RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap(),
        text
    );
    for ability in &mut compiled.abilities {
        ability.source.clear();
    }
    assert_source_blind_render(&compiled, text);

    assert!(compiled.abilities[0].display.is_some());
    let triggered = format!(
        "When this artifact enters, {}{}",
        text[..1].to_lowercase(),
        &text[1..]
    );
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004803",
        "name": "Generic Topdeck and Return",
        "layout": "normal",
        "mana_cost": "{5}{U}",
        "type_line": "Artifact",
        "oracle_text": triggered,
    })
    .to_string();
    let mut compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
    assert!(compiled.abilities[0].display.is_some());
    for ability in &mut compiled.abilities {
        ability.source.clear();
    }
    assert_source_blind_render(&compiled, &triggered);
}

fn assert_source_blind_render(compiled: &crate::CompiledCard, expected: &str) {
    let ruleset = default_ruleset().unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(compiled)).unwrap();
    let catalog = build_catalog(vec![compiled.clone()], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), expected);
}
