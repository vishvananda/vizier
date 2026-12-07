use crate::{
    CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset,
    ruleset_for_cards,
};

pub(crate) fn run() {
    basic_land_search_roundtrips("it", true);
    basic_land_search_roundtrips("it", false);
    basic_land_search_roundtrips("that card", true);
}

fn basic_land_search_roundtrips(reference: &str, tapped: bool) {
    let ruleset = default_ruleset().unwrap();
    let text = format!(
        "Search your library for a basic land card, put {reference} onto the battlefield{}, then shuffle.",
        if tapped { " tapped" } else { "" }
    );
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000004703",
        "name": "Generic Basic Land Search",
        "layout": "normal",
        "mana_cost": "{2}{G}",
        "type_line": "Instant",
        "oracle_text": text,
    });
    let mut compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
    assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
    assert_eq!(compiled.abilities.len(), 1);
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [
            vizier_rules::Operation::ConstBool { value, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SearchBasicLandToBattlefield,
                continuation_slot: Some(0), ..
            },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::ShuffleLibrary,
                continuation_slot: None, ..
            },
            vizier_rules::Operation::Return,
        ] if *value == tapped
    ));
    compiled.abilities[0].source.clear();

    let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let catalog = build_catalog(vec![compiled], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), text);
}
