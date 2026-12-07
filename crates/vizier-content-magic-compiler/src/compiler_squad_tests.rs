pub(crate) fn printed_costs_compile_render_and_roundtrip_and_refuse_mutants() {
    for text in [
        "Squad {0}",
        "Squad {2}",
        "Squad {1}{W}",
        "Squad {W/U}",
        "Squad—Exile four cards from your graveyard.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000157001", "name":"Generic Squad Subject", "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Robot", "power":"3", "toughness":"4", "oracle_text":text, "keywords":["Squad"]}).to_string();
        let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert!(
            card.coverage.diagnostics.is_empty(),
            "{:?}",
            card.coverage.diagnostics
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let mut catalog = loaded.catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        let program = catalog.abilities[0].programs.resolution.unwrap();
        catalog.programs[program.index() as usize]
            .operations
            .clear();
        assert!(
            !crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .is_complete()
        );
    }
}
