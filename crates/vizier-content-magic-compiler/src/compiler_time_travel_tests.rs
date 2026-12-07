use crate::{compile_json_line, default_ruleset};

pub(crate) fn time_travel_compiles_renders_and_roundtrips() {
    for (text, expected) in [
        ("Time travel.", "Time travel."),
        ("Time travel three times.", "Time travel three times."),
        (
            "Time travel. (For each suspended card you own and each permanent you control with a time counter on it, you may add or remove a time counter.)\nDraw a card.",
            "Time travel.\nDraw a card.",
        ),
        ("Time travel.\nStorm", "Time travel.\nStorm"),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000017156", "name":"Generic Chronology Spell", "layout":"normal", "mana_cost":"{U}", "type_line":"Sorcery", "oracle_text":text, "keywords":["Time Travel"]}).to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap()).expect(text);
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(rendered, expected);
    }
}
