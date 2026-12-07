pub(crate) fn paradox_clauses_compile_render_and_roundtrip_without_identity_dispatch() {
    let rules = crate::default_ruleset().unwrap();
    for (kind, text) in [
        (
            "Instant",
            "Draw a card for each spell you've cast this turn from anywhere other than your hand.",
        ),
        (
            "Sorcery",
            "Generic Origin Observer deals X damage to each opponent and each creature they control, where X is 1 plus the number of spells you've cast from anywhere other than your hand this turn.",
        ),
        (
            "Creature",
            "Whenever you cast a spell from anywhere other than your hand, create a 2/2 red Alien Warrior creature token.",
        ),
        (
            "Creature",
            "Whenever you cast a spell from anywhere other than your hand, double the number of +1/+1 counters on this creature.",
        ),
        (
            "Artifact",
            "Whenever you cast a spell from anywhere other than your hand, double the number of charge counters on this artifact.",
        ),
    ] {
        for labelled in [false, true] {
            let text = if labelled {
                format!("Paradox — {text}")
            } else {
                text.into()
            };
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000fa31", "name": "Generic Origin Observer",
                "layout": "normal", "type_line": kind, "mana_cost": "{1}{U}", "power": "2", "toughness": "3",
                "oracle_text": text, "keywords": if labelled { vec!["Paradox"] } else { vec![] },
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(catalog.canonical_hash(), loaded.catalog.canonical_hash());
        }
    }
}
