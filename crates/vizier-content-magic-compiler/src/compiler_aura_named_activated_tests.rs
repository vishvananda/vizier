pub(crate) fn honest_work_oracle_compiles_as_typed_aura_support() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000c91",
        "name": "Generic Counter Clearing Aura",
        "layout": "normal",
        "mana_cost": "{U}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature an opponent controls\nWhen this Aura enters, tap enchanted creature and remove all counters from it.\nEnchanted creature loses all abilities and is a Citizen with base power and toughness 1/1 and \"{T}: Add {C}\" named Humble Merchant. (It loses all other creature types and names.)",
        "colors": ["U"],
        "keywords": ["Enchant"]
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("default ruleset");
    let card = crate::compile_oracle_fixture(&source, &ruleset)
        .unwrap_or_else(|failure| panic!("{:#?}", failure.diagnostics));
    let catalog = crate::compile_catalog(
        &ruleset,
        vec![card.clone()],
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap_or_else(|failure| panic!("{failure:#?}"));
    let definition_catalog = &catalog.catalog;
    let render = |catalog: &crate::DefinitionCatalog| {
        crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(catalog)
            .expect("render canonical Oracle text")
    };
    let expected = serde_json::from_str::<serde_json::Value>(&source).unwrap()["oracle_text"]
        .as_str()
        .unwrap()
        .to_owned();
    #[cfg(feature = "oracle-grammar")]
    assert_eq!(
        render(definition_catalog),
        expected
            .strip_suffix(" (It loses all other creature types and names.)")
            .unwrap()
    );
    #[cfg(not(feature = "oracle-grammar"))]
    assert_eq!(render(definition_catalog), expected);
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(loaded.catalog.abilities, definition_catalog.abilities);
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
}
