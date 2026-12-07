pub(crate) fn assert_packet_artifact_round_trip(source: &str) {
    let rules = crate::default_ruleset().expect("rules");
    let compiled = crate::compile_json_line(source, &rules).expect("compiled artifact source");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("packet artifact");
    let loaded = crate::load_cardpack(&bytes).expect("loaded packet artifact");
    assert_eq!(
        crate::encode_cardpack(&loaded).expect("encoded packet artifact"),
        bytes
    );
    let parsed: crate::CardSource = serde_json::from_str(source).expect("Oracle source");
    let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let actual = report.plain_text(&loaded.catalog).expect("plain text");
    let expected = parsed.oracle_text.expect("Oracle text");
    assert_eq!(
        crate::normalize_oracle_for_comparison(&actual, &parsed.keywords).unwrap(),
        crate::normalize_oracle_for_comparison(&expected, &parsed.keywords).unwrap()
    );
}
