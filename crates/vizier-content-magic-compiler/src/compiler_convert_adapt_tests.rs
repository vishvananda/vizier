pub(crate) fn converted_adapt_uses_the_existing_actions_and_keeps_its_zero_counter_guard() {
    let rules = crate::default_ruleset().unwrap();
    for amount in [0, 1, 3, 7] {
        let text = format!("{{U}}{{U}}{{U}}: Convert Generic, then adapt {amount}.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a162",
            "name": "Generic, Front // Generic, Back", "layout": "transform",
            "card_faces": [
                {"name": "Generic, Front", "type_line": "Artifact Creature — Robot", "power": "3", "toughness": "4", "oracle_text": ""},
                {"name": "Generic, Back", "type_line": "Artifact — Vehicle", "power": "3", "toughness": "4", "oracle_text": text}
            ],
        }).to_string();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        assert_eq!(
            vizier_content_magic::convert_adapt_program::decode(&compiled.abilities[0].program),
            Some(amount)
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let face = loaded.catalog.cards[0].faces[1];
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_face(loaded.catalog.cards[0].id, face);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&loaded.catalog).unwrap(), text);
        let mut mutant = compiled.abilities[0].program.clone();
        mutant.operations.remove(0);
        assert_eq!(
            vizier_content_magic::convert_adapt_program::decode(&mutant),
            None
        );
    }
}
