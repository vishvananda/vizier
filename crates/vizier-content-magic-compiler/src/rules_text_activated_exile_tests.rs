use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

pub(super) fn activated_single_target_exile_renders_its_complete_cost() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000098",
        "name": "Generic Exiling Relic",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": "Artifact",
        "oracle_text": "{4}, {T}, Exile this artifact: Exile target creature."
    })
    .to_string();
    let ruleset = default_ruleset().expect("default ruleset");
    let card = crate::compile_oracle_fixture(&source, &ruleset).expect("compiled artifact");
    let linked_ruleset =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = build_catalog(vec![card], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);

    assert!(report.is_complete(), "render errors: {:#?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rendered text"),
        "{4}, {T}, Exile this artifact: Exile target creature."
    );
}
