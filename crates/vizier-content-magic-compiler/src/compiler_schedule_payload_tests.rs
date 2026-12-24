use crate::{ReminderPolicy, RulesTextRenderer};

#[test]
fn delayed_payloads_compile_and_render_with_and_without_cancellation() {
    for oracle in [
        "Whenever this creature deals damage to a player, that player loses 1 life at the beginning of their next draw step unless they pay {1} before that draw step.",
        "When this creature dies, create a 4/4 red Bird creature token with flying at the beginning of the next end step.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000329",
            "name": "Generic Delayed Trigger", "layout": "normal", "type_line": "Creature",
            "power": "2", "toughness": "2", "oracle_text": oracle,
        }).to_string();
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
    }
}
