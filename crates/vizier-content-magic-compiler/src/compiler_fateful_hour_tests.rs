use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn printed_conditions_compile_roundtrip_and_render_without_card_identity() {
    for (kind, text) in [
        (
            "Instant",
            "Counter target spell.\nFateful hour — If you have 5 or less life, draw a card.",
        ),
        (
            "Sorcery",
            "Create two 1/1 white Human creature tokens.\nFateful hour — If you have 5 or less life, create five of those tokens instead.",
        ),
        (
            "Creature",
            "Fateful hour — As long as you have 5 or less life, other creatures you control get +1/+4.",
        ),
        (
            "Creature",
            "Vigilance\nFateful hour — As long as you have 5 or less life, other creatures you control have vigilance.",
        ),
        (
            "Creature",
            "As long as you have 3 or less life, other creatures you control get +2/+1.",
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009801", "name":"Generic Life Guard", "layout":"normal", "type_line":kind, "oracle_text":text, "power":"2", "toughness":"4", "keywords":if text.starts_with("Vigilance") {vec!["Vigilance","Fateful hour"]} else {vec!["Fateful hour"]}}).to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap()).expect(text);
        assert_ne!(
            card.coverage.status,
            crate::CoverageStatus::Unsupported,
            "{text}: {:?}",
            card.coverage
        );
        let evidence = draft_evidence(&[card]).expect(text);
        let artifact = compile_cardpack_artifact(&source, &evidence).expect(text);
        let pack = load_cardpack(&artifact).unwrap();
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
