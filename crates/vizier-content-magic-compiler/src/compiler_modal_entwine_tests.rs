pub(crate) fn entwine_costs_and_modal_cardinality_reject_near_misses() {
    for cost in [
        "Entwine {3}{R}",
        "Entwine {G}{G}{G}",
        "Entwine {2}",
        "Entwine—Sacrifice three lands.",
    ] {
        let text = format!("Choose one —\n• You gain 2 life.\n• You gain 3 life.\n{cost}");
        let compiled = crate::compiler_modal::compile_test_modal(&text, &["Entwine"]).unwrap();
        let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (1, 2));
        assert!(choice.extension.entwine.is_some());
    }

    for text in [
        "Choose one —\n• You gain 2 life.\n• You gain 3 life.\nEntwine {T}",
        "Choose one —\n• You gain 2 life.\n• You gain 3 life.\nEntwine",
        "Choose one or both —\n• You gain 2 life.\n• You gain 3 life.\nEntwine {2}",
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(text, &["Entwine"]).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn entwine_catalog_roundtrip_renders_typed_cost_and_all_exemplar_effects() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Choose one —\n• Destroy target artifact.\n• Destroy target land.\nEntwine {3}{R}",
        "Choose one —\n• Create a 5/5 green Beast creature token.\n• Create five 1/1 green Insect creature tokens.\nEntwine {G}{G}{G}",
        "Choose one —\n• You gain 5 life.\n• Prevent the next 5 damage that would be dealt to target creature this turn.\nEntwine {2}",
        "Choose one —\n• Destroy target creature.\n• Return target creature card from your graveyard to the battlefield.\nEntwine—Sacrifice three lands.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e001", "name":"Generic Entwine Subject", "layout":"normal", "type_line":"Instant", "mana_cost":"{1}{U}", "oracle_text":text, "keywords":["Entwine"]}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile entwine");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
    }
}
