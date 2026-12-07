pub(super) fn linked_target_exile_compiles_renders_and_roundtrips() {
    let rules = crate::default_ruleset().unwrap();
    for (kind, type_line) in [
        ("creature", "Creature"),
        ("enchantment", "Enchantment"),
        ("artifact", "Artifact"),
    ] {
        for target in [
            "land",
            "creature",
            "artifact or enchantment",
            "nonland permanent an opponent controls",
        ] {
            let text = format!(
                "When this {kind} enters, exile target {target}.\nWhen this {kind} leaves the battlefield, return the exiled card to the battlefield under its owner's control."
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000e607",
                "name":"Generic Linked Host", "layout":"normal", "mana_cost":"{0}",
                "type_line":type_line,"power":"2","toughness":"2", "oracle_text":text})
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &rules).expect("compile linked pair");
            assert_eq!(card.abilities.len(), 2);
            assert_eq!(
                card.abilities[0].program,
                vizier_content_magic::linked_target_exile_program::entry()
            );
            assert_eq!(
                card.abilities[1].program,
                vizier_content_magic::champion_program::leave()
            );
            assert_eq!(
                card.abilities[0].link.unwrap().group,
                card.abilities[1].link.unwrap().group
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            assert_eq!(
                crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
                bytes
            );
            let mut mutant = catalog.clone();
            mutant.abilities[1].trigger.as_mut().unwrap().from_zone = None;
            assert!(
                !crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
                    .render_card(mutant.cards[0].id)
                    .is_complete()
            );
        }
    }
}
