pub(crate) fn graveyard_variants_compile_render_and_artifact_round_trip() {
    for (index, text) in [
        "This spell costs {1} less to cast for each creature card in your graveyard.",
        "This spell costs {2} less to cast for each creature card in your graveyard.",
        "This spell costs {1} less to cast for each creature card in your graveyard.\nHaste",
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012x}", 9700 + index),
            "name": format!("Generic Graveyard Subject {index}"), "layout":"normal",
            "mana_cost":"{4}{R}{R}", "type_line":"Creature — Warrior",
            "oracle_text":text, "power":"5", "toughness":"4", "keywords": if text.contains("Haste") { vec!["Haste"] } else { vec![] }
        }).to_string();
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert!(card.coverage.diagnostics.is_empty(), "{:?}", card.coverage);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let expected = text;
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), expected);
    }
}
