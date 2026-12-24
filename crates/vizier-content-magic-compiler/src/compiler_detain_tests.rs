pub(crate) fn detain_compiles_targets_triggers_cantrip_and_renders() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::ObjectPredicate as P;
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
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = serde_json::from_str(&source).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let card = result.expect(text);
        let matched = compiler.compile(&source, &ruleset).unwrap();
        let mut expected = matched.abilities[0].spec.targets.clone();
        // Node predicates bind the controller explicitly.
        let types = if text.contains("nonland") {
            P::Not(Box::new(P::CardTypes(
                crate::PermanentType::Land.runtime_bit(),
            )))
        } else {
            P::CardTypes(crate::PermanentType::Creature.runtime_bit())
        };
        expected[0].predicate = crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: P::All(vec![types, P::ControlledByOpponentOf(0)]),
            inputs: vec![crate::TargetSpecPredicateInput::Controller],
        };
        assert_eq!(card.abilities[0].spec.targets, expected, "{text}");
        if kind != "Sorcery" {
            assert_eq!(
                card.abilities[0].program, matched.abilities[0].program,
                "{text}"
            );
        }
        assert_ne!(card.coverage.status, crate::CoverageStatus::Unsupported);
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
