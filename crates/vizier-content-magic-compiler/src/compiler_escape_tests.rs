pub(crate) fn escape_lowering_round_trips_and_renders_typed_costs() {
    escape_preserves_compound_keyword_order();
    let ruleset = crate::default_ruleset().unwrap();
    for (printed, count) in [
        ("one other card", 1),
        ("three other cards", 3),
        ("five other cards", 5),
        ("12 other cards", 12),
    ] {
        let text = format!("Draw a card.\nEscape—{{2}}{{U}}, Exile {printed} from your graveyard.");
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007238", "name":"Generic Escape", "layout":"normal", "mana_cost":"{U}", "type_line":"Instant", "oracle_text":text, "keywords":["Escape"]}).to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        assert_eq!(
            compiled.card.faces[0].escape.as_ref().unwrap().exile_count,
            count
        );
        assert!(compiled.card.keywords.is_empty());
        assert!(compiled.coverage.mechanic_ids.contains("casting.escape"));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(
            loaded.catalog.faces[0].escape.as_ref().unwrap().exile_count,
            count
        );
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert!(
            rendered.starts_with("Draw a card.\nEscape—{2}{U}, Exile "),
            "{rendered}"
        );
    }
}

pub(crate) fn escape_rejects_duplicate_costs() {
    let ruleset = crate::default_ruleset().unwrap();
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007240", "name":"Generic Duplicate Escape", "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"1", "oracle_text":"Escape—{G}, Exile three other cards from your graveyard.\nEscape—{R}, Exile five other cards from your graveyard.", "keywords":["Escape"]}).to_string();
    assert!(crate::compile_json_line(&source, &ruleset).is_err());
}

fn escape_preserves_compound_keyword_order() {
    let ruleset = crate::default_ruleset().unwrap();
    for (text, expected) in [
        ("Cascade\nHaste", "Cascade\nHaste"),
        ("Haste\nCascade", "Haste\nCascade"),
        ("Cascade\nFlying\nHaste", "Cascade\nFlying, Haste"),
    ] {
        let escape = "Escape—{R}{G}, Exile three other cards from your graveyard.";
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000007241",
            "name":"Generic Escaping Cascade", "layout":"normal",
            "mana_cost":"{5}", "type_line":"Creature", "power":"2", "toughness":"2",
            "oracle_text":format!("{text}\n{escape}"),
            "keywords":if text.contains("Flying") { vec!["Haste","Escape","Flying","Cascade"] }
                       else { vec!["Haste","Escape","Cascade"] },
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        for policy in [crate::ReminderPolicy::None, crate::ReminderPolicy::Standard] {
            let rendered = crate::RulesTextRenderer::new(&catalog, policy)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            if policy == crate::ReminderPolicy::None {
                assert_eq!(rendered, format!("{expected}\n{escape}"));
            } else {
                assert!(
                    rendered.starts_with("Cascade\n") || rendered.starts_with("Haste"),
                    "{rendered}"
                );
                assert!(
                    rendered.ends_with(
                        " (You may cast this card from your graveyard for its escape cost.)"
                    ),
                    "{rendered}"
                );
            }
        }
    }
}
