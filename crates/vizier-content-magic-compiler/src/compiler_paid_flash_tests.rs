pub(crate) fn mana_flash_lowers_renders_and_roundtrips_with_spell_and_permanent_bodies() {
    let rules = crate::default_ruleset().unwrap();
    for (types, rest) in [
        ("Sorcery", "\nYou gain 1 life."),
        ("Creature", ""),
        ("Creature", "\nWhen this creature enters, draw a card."),
        (
            "Enchantment",
            "\nWhen this enchantment enters, exile target artifact or creature an opponent controls until this enchantment leaves the battlefield.",
        ),
    ] {
        let text = format!(
            "You may cast this spell as though it had flash if you pay {{1}}{{U}} more to cast it.{rest}"
        );
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f1a5","name":"Generic Paid Flash","layout":"normal","mana_cost":"{2}","type_line":types,"power":"2","toughness":"3","oracle_text":text}).to_string();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        assert_eq!(
            compiled.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            compiled.coverage
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        assert!(pack.catalog.abilities.iter().any(|a| matches!(&a.additional_costs[..], [vizier_content_magic::AdditionalCostDefinition::Flash(mana)] if mana.symbols.len() == 2)));
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
