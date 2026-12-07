pub(crate) fn compiles_renders_and_roundtrips_payment_predicates() {
    let rules = crate::default_ruleset().unwrap();
    for (ty, text) in [
        (
            "Sorcery",
            "Draw a card.\nAdamant — If at least three blue mana was spent to cast this spell, scry 2.",
        ),
        (
            "Sorcery",
            "Draw three cards.\nAdamant — If at least three blue mana was spent to cast this spell, scry 3.",
        ),
        (
            "Sorcery",
            "Adamant — If at least three blue mana was spent to cast this spell, scry 3.",
        ),
        (
            "Creature",
            "Adamant — If at least three white mana was spent to cast this spell, this creature enters with a +1/+1 counter on it.",
        ),
        (
            "Artifact Creature",
            "Adamant — When this creature enters, if at least three mana of the same color was spent to cast it, draw a card.",
        ),
    ] {
        for word in [true, false] {
            let unlabelled = text.replace("Adamant — ", "");
            let text = if word { text } else { &unlabelled };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ad01", "name":"Generic Casting Payment", "layout":"normal", "mana_cost":"{3}{U}", "type_line":ty, "power":"2", "toughness":"3", "oracle_text":text, "keywords":if word { vec!["Adamant"] } else { vec![] }}).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(compiled.abilities.len(), 1);
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let decoded = crate::load_cardpack(&bytes).unwrap();
            let report =
                crate::RulesTextRenderer::new(&decoded.catalog, crate::ReminderPolicy::None)
                    .render_card(decoded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&decoded.catalog).unwrap(), text);
            assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        }
    }
}
