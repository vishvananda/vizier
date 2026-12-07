pub(crate) fn detain_compiles_targets_triggers_cantrip_and_renders() {
    let ruleset = crate::default_ruleset().unwrap();
    let texts = [
        (
            "Sorcery",
            "Detain target nonland permanent an opponent controls.",
        ),
        ("Sorcery", "Detain target creature an opponent controls."),
        (
            "Sorcery",
            "Detain up to two target creatures your opponents control.",
        ),
        (
            "Creature",
            "When this creature enters, detain target creature an opponent controls.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, detain target creature an opponent controls.",
        ),
        (
            "Sorcery",
            "Detain target creature an opponent controls. (Until your next turn, that creature can't attack or block and its activated abilities can't be activated.)\nDraw a card.",
        ),
    ];
    for (kind, text) in texts {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001235", "name":"Generic Detainer", "layout":"normal", "type_line":kind, "mana_cost":"{1}{U}", "oracle_text":text, "power":"2", "toughness":"2", "keywords":["Detain"]}).to_string();
        let card = crate::compile_json_line(&source, &ruleset).expect(text);
        assert!(
            card.coverage.status != crate::CoverageStatus::Unsupported,
            "{:?}",
            card.coverage
        );
        if matches!(
            text,
            "Detain target creature an opponent controls."
                | "Detain up to two target creatures your opponents control."
        ) {
            assert_eq!(
                card.abilities[0].spec.targets[0].predicate,
                crate::TargetSpecPredicate::OpponentPermanentTypes(vec![
                    crate::PermanentType::Creature
                ])
            );
        }
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect(text)
        .catalog;
        let rendered = vizier_content_magic::RulesTextRenderer::new(
            &catalog,
            vizier_content_magic::ReminderPolicy::None,
        )
        .render_card(catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{text}: {:?}", rendered.errors);
        let expected = vizier_content_text::strip_reminders(text)
            .unwrap()
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(rendered.plain_text(&catalog).unwrap(), expected);
    }
}
