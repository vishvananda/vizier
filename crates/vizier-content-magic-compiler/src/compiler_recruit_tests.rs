pub(crate) fn recruit_hosts_compile_and_render_without_source_identity() {
    let base = crate::default_ruleset().unwrap();
    for (type_line, text) in [
        ("Sorcery", "Recruit."),
        ("Artifact", "{1}: Recruit."),
        (
            "Creature — Bird",
            "Flying\nWhen this creature enters, recruit.",
        ),
        (
            "Creature — Human Scout",
            "When this creature dies, recruit.",
        ),
        (
            "Artifact — Vehicle",
            "Whenever you attack, recruit.\nCrew 2",
        ),
    ] {
        for reminder in [false, true] {
            let oracle = if reminder {
                text.replace("recruit.", "recruit. (Draw a card, then discard a card. If you discarded a nonland card, create a 1/1 white Human Soldier creature token.)")
            } else {
                text.to_owned()
            };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007170",
            "name":"Generic Recruit Host", "layout":"normal", "mana_cost":"{0}",
            "type_line":type_line, "power":"2", "toughness":"2", "oracle_text":oracle, "keywords": if text.contains("Crew") { vec!["Crew", "Recruit"] } else if text.contains("Flying") { vec!["Flying", "Recruit"] } else { vec!["Recruit"] }}).to_string();
            let card = crate::compile_oracle_fixture(&source, &base)
                .unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &rules).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(
                crate::normalize_oracle_for_comparison(&rendered, &[]).unwrap(),
                crate::normalize_oracle_for_comparison(text, &[]).unwrap(),
            );
            assert_eq!(catalog.tokens.len(), 1);
        }
    }
}
