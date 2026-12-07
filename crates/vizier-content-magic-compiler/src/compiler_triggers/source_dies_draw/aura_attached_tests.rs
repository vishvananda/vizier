use crate::{CoverageStatus, ReminderPolicy, RulesTextRenderer};

const TEXT: &str = "Enchant creature\nEnchanted creature gets +2/+0 and has \"When this creature dies, draw a card.\"";

pub(super) fn attached_creature_death_draw_renders_dies() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f198",
        "name": "Generic Death Draw Aura",
        "layout": "normal",
        "mana_cost": "{1}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": TEXT,
    })
    .to_string();
    let card = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), TEXT);
}
