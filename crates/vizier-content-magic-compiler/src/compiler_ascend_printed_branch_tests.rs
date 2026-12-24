use crate::{ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards};

#[test]
fn printed_ascend_branches_compile_and_render() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{Operation, QueryKind, ValueType};

    for (source, expected) in [
        (
            include_str!("../../vizier-compliance/src/testdata/printed-ascend/pride.json"),
            "Ascend\nCreatures you control get +1/+1 until end of turn. If you have the city's blessing, those creatures get +2/+2 until end of turn instead.",
        ),
        (
            include_str!("../../vizier-compliance/src/testdata/printed-ascend/secrets.json"),
            "Ascend\nDraw two cards. If you have the city's blessing, draw three cards instead.",
        ),
    ] {
        let rules = default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let input = serde_json::from_str(source).unwrap();
        let (path, result) = compiler.compile_with_path(&input, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.expect("full printed Ascend card");
        let [spell] = card.abilities.as_slice() else {
            panic!("one resolution program");
        };
        assert_eq!(spell.ordinal, 1);
        assert!(spell.display.is_some());
        assert!(matches!(spell.program.operations.as_slice(), [
            Operation::Query { out, kind: QueryKind::PlayerHasCitysBlessing, inputs },
            Operation::If { condition, then_operations, else_operations },
            Operation::Return,
        ] if out == condition && matches!(inputs.as_slice(), [controller]
            if controller.value_type == ValueType::Player && spell.program.parameters.contains(controller))
            && !then_operations.is_empty() && !else_operations.is_empty()));
        let linked = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        let ascend = catalog.registries.keywords.id_for("Ascend").unwrap();
        assert_eq!(catalog.faces[0].keywords, [ascend]);
        assert_eq!(catalog.faces[0].keyword_ordinals, [0]);
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        let evidence =
            crate::draft_evidence(&[crate::compile_oracle_fixture(source, &rules).unwrap()])
                .unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let decoded = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(decoded.is_complete(), "{:?}", decoded.errors);
        assert_eq!(decoded.plain_text(&loaded.catalog).unwrap(), expected);
    }
}
