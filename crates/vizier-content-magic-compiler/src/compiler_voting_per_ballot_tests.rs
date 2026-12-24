pub(crate) fn generic_counter_life_and_token_ballots_scale_and_render() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Council's dilemma — When this creature enters, starting with you, each player votes for sprout or harvest. Put two +1/+1 counters on this creature for each sprout vote. You gain 3 life for each harvest vote.",
        "Council's dilemma — When this creature enters, starting with you, each player votes for strength or numbers. Put a +1/+1 counter on this creature for each strength vote and create a 1/1 white Soldier creature token for each numbers vote.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f31", "name":"Generic Ballot Host", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2", "oracle_text":text, "keywords":["Council's dilemma"]});
        let card = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        let program = &card.abilities[0].program;
        ruleset.verify(program).unwrap();
        // A single vote already has unit weight. Only coefficients in the
        // printed expression require a multiplication on the node path.
        let products = |program: &vizier_rules::Program| {
            program
                .operations
                .iter()
                .filter(|op| matches!(op, vizier_rules::Operation::CheckedMultiply { .. }))
                .count()
        };
        assert_eq!(
            products(program),
            if text.contains("two +1/+1") { 2 } else { 0 }
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn spell_payoffs_compile_and_render() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Council's dilemma — Starting with you, each player votes for death or taxes. Each opponent sacrifices a creature of their choice for each death vote and discards a card for each taxes vote.",
        "Council's dilemma — Starting with you, each player votes for time or money. For each time vote, take an extra turn after this one. For each money vote, choose a permanent owned by the voter and gain control of it. Exile Generic Ballot Host.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f32", "name":"Generic Ballot Host", "layout":"normal", "type_line":"Sorcery", "oracle_text":text, "keywords":["Council's dilemma"]});
        let card = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        ruleset.verify(&card.abilities[0].program).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}
