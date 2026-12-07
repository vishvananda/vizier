//! Compiler, content, hash and rendered-text contracts for nonmana splice costs.

pub(crate) fn other_splice_costs_compile_roundtrip_hash_and_render() {
    let ruleset = crate::default_ruleset().unwrap();
    for cost in [
        "Exile four cards from your graveyard",
        "Exile six cards from your graveyard",
        "Return a land you control to its owner's hand",
        "Return two Islands you control to their owner's hand",
        "An opponent gains 5 life",
    ] {
        let text = format!("You gain 3 life.\nSplice onto Arcane—{cost}.");
        let json = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004749", "name":"Generic Other Cost Splice", "layout":"normal", "type_line":"Instant — Arcane", "oracle_text":text}).to_string();
        let card = crate::compile_json_line(&json, &ruleset).unwrap();
        let mut mutant = card.clone();
        mutant.card.faces[0].splice[0].additional_costs.clear();
        assert_ne!(
            card.structured_evidence_hash(),
            mutant.structured_evidence_hash()
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(pack.catalog.faces[0].splice[0].additional_costs.len(), 1);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}

pub(crate) fn conditional_splice_destruction_uses_typed_guards_and_renders() {
    let ruleset = crate::default_ruleset().unwrap();
    for (name, subject) in [
        ("Generic Swamp Reader", "Swamp"),
        ("Generic Island Reader", "Island"),
    ] {
        let text = format!(
            "If you control a {subject}, destroy target nonblack creature.\nSplice onto Arcane—Exile four cards from your graveyard."
        );
        let json = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000004750", "name":name, "layout":"normal", "mana_cost":"{1}{B}{B}", "type_line":"Instant — Arcane", "oracle_text":text}).to_string();
        let card = crate::compile_json_line(&json, &ruleset).unwrap();
        assert_eq!(card.card.faces[0].splice.len(), 1);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let pack =
            crate::load_cardpack(&crate::compile_cardpack_artifact(&json, &evidence).unwrap())
                .unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id)
            .plain_text(&pack.catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}
