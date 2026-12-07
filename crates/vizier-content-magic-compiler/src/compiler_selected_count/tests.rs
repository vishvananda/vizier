pub(crate) fn subtype_counts_use_typed_selection_and_roundtrip_the_program() {
    for subtype in ["Rat", "Elf", "Advisor"] {
        let text = format!("This creature gets +2/+1 for each other {subtype} you control.");
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000913", "name":"Generic Count Subject", "layout":"normal", "mana_cost":"{1}", "type_line":format!("Creature — {subtype}"), "oracle_text":text, "power":"2", "toughness":"2"}).to_string();
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(&source, &rules).unwrap();
        assert!(compiled.coverage.diagnostics.is_empty());
        assert!(matches!(
            vizier_content_magic::decode_static_operation(&compiled.abilities[0].program).unwrap(),
            vizier_content_magic::StaticOperation::ModifyPowerToughnessByOtherControlledSubtype {
                power: 2,
                toughness: 1,
                ..
            }
        ));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let loaded = crate::load_cardpack(
            &crate::compile_oracle_fixture_artifact_with_ruleset(&source, &evidence, &rules)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .unwrap(),
            text
        );
    }
}
