pub(crate) fn vivid_variants_compile_render_and_round_trip() {
    for (text, power) in [
        (
            "Vivid — {T}: For each color among permanents you control, add one mana of that color.",
            "1",
        ),
        (
            "Vivid — This spell costs {1} less to cast for each color among permanents you control.\nReach, trample",
            "6",
        ),
        (
            "Double strike\nVivid — Generic Subject's power is equal to the number of colors among permanents you control.",
            "*",
        ),
        (
            "Flying\nVivid — When this creature enters, draw cards equal to the number of colors among permanents you control.",
            "3",
        ),
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a108", "name":"Generic Subject", "layout":"normal", "type_line":"Creature — Elemental", "mana_cost":"{3}{G}", "oracle_text":text, "power":power, "toughness":"4", "keywords":["Vivid"]}).to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        assert!(
            compiled.coverage.diagnostics.is_empty(),
            "{:?}",
            compiled.coverage
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let rendered = report.plain_text(&pack.catalog).unwrap();
        assert_eq!(rendered.to_lowercase(), text.to_lowercase());
        assert!(
            rendered.contains("among permanents you control"),
            "{rendered}"
        );
    }
}
