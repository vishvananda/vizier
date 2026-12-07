//! A subtype-only grant and a creature-qualified grant have distinct selectors.
pub(super) fn keyword_grants_preserve_plural_vocabulary_and_creature_qualifiers() {
    let ruleset = crate::default_ruleset().unwrap();
    for (subtype, plural) in [
        ("Elf", "Elves"),
        ("Dwarf", "Dwarves"),
        ("Mouse", "Mice"),
        ("Sliver", "Slivers"),
    ] {
        let oracle =
            format!("Other {subtype} creatures have forestwalk.\nOther {plural} have shroud.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f620",
            "name": "Generic Keyword Lord", "layout": "normal", "mana_cost": "{G}{G}",
            "type_line": format!("Creature — {subtype}"), "power": "2", "toughness": "2",
            "oracle_text": oracle,
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let render = |policy| {
            let report = crate::RulesTextRenderer::new(&loaded.catalog, policy)
                .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            report.plain_text(&loaded.catalog).unwrap()
        };
        assert_eq!(render(crate::ReminderPolicy::None), oracle);
        assert_eq!(
            render(crate::ReminderPolicy::Standard),
            format!(
                "Other {subtype} creatures have forestwalk. (They can't be blocked as long as defending player controls a Forest.)\nOther {plural} have shroud. (They can't be the targets of spells or abilities.)"
            )
        );
    }
}
