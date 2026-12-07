pub(crate) fn void_compiles_renders_and_roundtrips() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, (kind, text)) in [
        ("Creature", "Void — At the beginning of your end step, if a nonland permanent left the battlefield this turn or a spell was warped this turn, you draw a card and lose 1 life."),
        ("Creature", "At the beginning of your end step, if a nonland permanent left the battlefield this turn or a spell was warped this turn, put a +1/+1 counter on this creature."),
        ("Creature", "Reach\nVoid — At the beginning of your end step, if a nonland permanent left the battlefield this turn or a spell was warped this turn, put a +1/+1 counter on this creature."),
        ("Sorcery", "Generic Void Subject deals 2 damage to any target.\nVoid — Generic Void Subject deals 3 damage instead if a nonland permanent left the battlefield this turn or a spell was warped this turn."),
    ].into_iter().enumerate() {
        let source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012x}", 8000+index), "name":"Generic Void Subject", "layout":"normal", "mana_cost":"{2}{B}", "type_line":kind, "oracle_text":text, "power":"2", "toughness":"3", "keywords": if text.starts_with("Reach") { vec!["Reach", "Void"] } else if text.contains("Void —") { vec!["Void"] } else { vec![] }}).to_string();
        let card = crate::compile_json_line(&source, &ruleset).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None).render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
