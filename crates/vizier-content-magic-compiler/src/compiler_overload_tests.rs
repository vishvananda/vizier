use crate::OracleGrammarCompiler;

fn source(text: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009696", "name":"Generic Overload Spell", "layout":"normal", "mana_cost":"{R}", "type_line":"Instant", "oracle_text":text, "keywords":["Overload"]}).to_string()
}

#[test]
fn overload_forms_costs_programs_and_rules_text_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for body in [
        "Target creature you control gets +2/+0 until end of turn.",
        "Target creature you control gets +2/+2 until end of turn.",
        "Target creature you control gets +0/+1 and gains hexproof until end of turn.",
        "Target creature you control gets +1/+0 and gains first strike until end of turn.",
        "Target creature gets -1/-1 until end of turn.",
    ] {
        let text = format!(
            "{body}\nOverload {{2}}{{R}} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")"
        );
        let input = source(&text);
        let compiled = grammar
            .compile_json_line(&input, &ruleset)
            .expect("generic overload compiles");
        let forms = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert!(forms.extension.overload.is_some());
        assert_eq!(forms.modes[0].targets.len(), 1);
        assert!(forms.modes[1].targets.is_empty());
        assert!(compiled.card.keywords.is_empty());
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = grammar
            .compile_cardpack_artifact(&input, &evidence)
            .unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        let ability = &loaded.catalog.abilities[0];
        let forms = ability.mode_choice.as_ref().unwrap();
        let cost = loaded.catalog.cost(forms.overload.unwrap()).unwrap();
        assert_eq!(
            cost.symbols,
            vec![
                crate::ManaSymbol::Generic(2),
                crate::ManaSymbol::Kind(vizier_content_magic::ManaKind::Red)
            ]
        );
        assert_ne!(forms.modes[0].program, forms.modes[1].program);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(rendered, format!("{body}\nOverload {{2}}{{R}}"));
    }
}

#[test]
fn overload_refuses_missing_duplicate_and_malformed_costs() {
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let body = "Target creature you control gets +2/+0 until end of turn.";
    for suffix in [
        "",
        "\nOverload",
        "\nOverload R",
        "\nOverload {R}, pay 2 life",
        "\nOverload {R}\nOverload {2}{R}",
    ] {
        assert!(
            grammar
                .compile_json_line(&source(&format!("{body}{suffix}")), &ruleset)
                .is_err(),
            "{suffix:?}"
        );
    }
}
