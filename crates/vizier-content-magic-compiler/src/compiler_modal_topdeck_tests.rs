use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};
use vizier_rules::{Operation, QueryKind};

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
    assert_source_blind_render(&compiled, Some(text));

    // A controller's library and a different placement cannot render as owner/top.
    for change_owner in [true, false] {
        let mut changed = compiled.clone();
        let mut mutated = false;
        for operation in &mut changed.abilities[0].modes[0].program.operations {
            match operation {
                Operation::Query { kind, .. } if change_owner && *kind == QueryKind::Owner => {
                    *kind = QueryKind::Controller;
                    mutated = true;
                }
                Operation::ConstInt { value, .. } if !change_owner && *value == 0 => {
                    *value = 1;
                    mutated = true;
                }
                _ => {}
            }
        }
        assert!(mutated);
        assert_source_blind_render(&changed, None);
    }
}

fn assert_source_blind_render(compiled: &crate::CompiledCard, expected: Option<&str>) {
    let ruleset = default_ruleset().unwrap();
    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(compiled)).unwrap();
    let catalog = build_catalog(vec![compiled.clone()], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    if let Some(text) = expected {
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    } else {
        assert!(
            !report.is_complete(),
            "unexpected rendering: {:?}",
            report.plain_text(&catalog)
        );
    }
}
