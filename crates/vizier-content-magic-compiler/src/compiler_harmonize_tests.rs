fn source(clause: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000007180",
        "name": "Generic Harmonize Subject", "layout": "normal", "mana_cost": "{U}",
        "type_line": "Sorcery", "oracle_text": format!("Draw a card.\n{clause}"),
        "keywords": ["Harmonize"],
    })
    .to_string()
}

pub(crate) fn printed_costs_compile_render_and_roundtrip() {
    let rules = crate::default_ruleset().unwrap();
    for cost in ["{0}", "{5}", "{5}{U}", "{5}{G}{U}{R}", "{X}{U}", "{G/U}"] {
        let source = source(&format!("Harmonize {cost}"));
        let compiled = crate::compile_oracle_fixture(&source, &rules)
            .unwrap_or_else(|error| panic!("{cost}: {error:?}"));
        assert!(
            compiled.coverage.diagnostics.is_empty(),
            "{:?}",
            compiled.coverage.diagnostics
        );
        assert!(compiled.card.faces[0].harmonize_cost.is_some());
        assert!(compiled.card.faces[0].flashback_cost.is_none());
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            format!("Draw a card.\nHarmonize {cost}")
        );
    }
}

pub(crate) fn near_misses_do_not_erase_costs() {
    let rules = crate::default_ruleset().unwrap();
    for clause in [
        "Harmonize",
        "Harmonized {1}",
        "Harmonize {T}",
        "Harmonize {1}: Draw a card.",
        "Harmonize—Sacrifice a creature.",
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(clause), &rules).is_err(),
            "{clause}"
        );
    }
}
