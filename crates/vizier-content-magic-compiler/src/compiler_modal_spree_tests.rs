pub(crate) fn recognizes_costed_modes_and_refuses_near_misses() {
    for heading in ["Spree", "Spree (Choose one or more additional costs.)"] {
        let text = format!(
            "{heading}\n+ {{1}}{{G}} — You gain 2 life.\n+ {{0}} — You gain 3 life.\n+ {{R}}{{R}} — You gain 4 life."
        );
        let compiled = crate::compiler_modal::compile_test_modal(&text, &["Spree"]).unwrap();
        let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (1, 3));
        assert_eq!(choice.extension.spree_costs.len(), 3);
        assert_eq!(
            choice.extension.spree_costs[0].symbols,
            [
                crate::ManaSymbol::Generic(1),
                crate::ManaSymbol::Kind(crate::ManaKind::Green)
            ]
        );
    }
    for text in [
        "Spree\n+ {2} — You gain 2 life.",
        "Choose one —\n+ {2} — You gain 2 life.\n+ {2} — You gain 3 life.",
        "Spree\n• You gain 2 life.\n• You gain 3 life.",
        "Spree\n+ {T} — You gain 2 life.\n+ {2} — You gain 3 life.",
        "Spree\n+ {2} — Nonsense.\n+ {2} — You gain 3 life.",
    ] {
        assert!(
            crate::compiler_modal::compile_test_modal(text, &["Spree"]).is_err(),
            "{text}"
        );
    }
}

pub(crate) fn catalog_roundtrip_renders_costs_and_modes_from_typed_ir() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Spree (Choose one or more additional costs.)\n+ {2} — Generic Subject deals 4 damage to target creature.\n+ {2} — Destroy target artifact.",
        "Spree\n+ {2} — Generic Subject deals 4 damage to target creature.\n+ {2} — Destroy target artifact.",
        "Spree\n+ {1}{G} — You gain 2 life.\n+ {0} — You gain 3 life.\n+ {R}{R} — You gain 4 life.",
        "Spree\n+ {W/U} — You gain 2 life.\n+ {2/G} — You gain 3 life.\n+ {G/P} — You gain 4 life.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f172", "name":"Generic Subject", "layout":"normal", "type_line":"Instant", "mana_cost":"{R}", "oracle_text":text, "keywords":["Spree"]}).to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert_eq!(compiled.abilities.len(), 1);
        assert!(compiled.card.keywords.is_empty());
        let mut altered = compiled.abilities[0].clone();
        altered
            .spec
            .mode_choice
            .as_mut()
            .unwrap()
            .extension
            .spree_costs[0]
            .symbols = vec![crate::ManaSymbol::Generic(999)];
        assert_ne!(
            compiled.abilities[0].evidence_hash(),
            altered.evidence_hash()
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let mut altered = loaded.catalog.clone();
        altered.abilities[0]
            .mode_choice
            .as_mut()
            .unwrap()
            .spree_costs
            .clear();
        assert_ne!(loaded.catalog.canonical_hash(), altered.canonical_hash());
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            text.replace(" (Choose one or more additional costs.)", "")
        );
    }
}
