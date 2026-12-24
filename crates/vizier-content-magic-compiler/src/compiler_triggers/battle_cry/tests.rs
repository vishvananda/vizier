use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, encode_cardpack, load_cardpack,
};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b091",
        "name": "Generic Attack Support", "layout": "normal",
        "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

fn oracle_forms_compile_render_and_roundtrip_shared_set_modifier() {
    let ruleset = default_ruleset().unwrap();
    for (text, count) in [
        ("Battle cry", 1),
        (
            "Battle cry (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)",
            1,
        ),
        ("Battle cry\nBattle cry", 2),
        ("Battle cry, battle cry", 2),
        ("Battle cry\nThis creature attacks each combat if able.", 1),
    ] {
        // Oracle text, including a compound line, is sufficient without metadata.
        let source = source(text, &[]);
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let report = RulesTextRenderer::new(&loaded.catalog, policy)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                rendered.to_lowercase().matches("battle cry").count(),
                count,
                "{rendered}"
            );
        }
    }
}

fn metadata_does_not_compile_near_misses() {
    let ruleset = default_ruleset().unwrap();
    for text in [
        "Battle",
        "Battle crying",
        "Battle cry 2",
        "Battle cry whenever it blocks.",
    ] {
        assert!(
            compile_json_line(&source(text, &["Battle Cry"]), &ruleset).is_err(),
            "{text}"
        );
    }
}

// Keep these focused assertions in the retained keyword test inventory.
pub(crate) fn assert_battle_cry_contract() {
    oracle_forms_compile_render_and_roundtrip_shared_set_modifier();
    metadata_does_not_compile_near_misses();
}
