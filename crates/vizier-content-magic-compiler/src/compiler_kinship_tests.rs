use crate::default_ruleset;

pub(crate) fn kinship_payoffs_compile_as_typed_programs() {
    let rules = default_ruleset().unwrap();
    for payoff in [
        "you gain 4 life.",
        "each opponent loses 2 life.",
        "each opponent mills three cards.",
        "each opponent discards a card.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009071",
            "name": "Generic Kinship Observer", "layout": "normal", "type_line": "Creature — Wizard",
            "power": "2", "toughness": "3", "keywords": ["Kinship"],
            "oracle_text": format!("Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, {payoff}")
        }).to_string();
        let input = serde_json::from_str(&source).unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = grammar.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{payoff}: {:?}",
            grammar.audit_nodes(&input)
        );
        let compiled = result.unwrap();
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .starts_with(&vizier_content_magic::kinship::prefix())
        );
        assert_eq!(compiled.abilities.len(), 1);
        let catalog = crate::build_catalog(
            vec![compiled.clone()],
            &crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap(),
        )
        .unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{payoff}: {:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            serde_json::from_str::<serde_json::Value>(&source).unwrap()["oracle_text"]
                .as_str()
                .unwrap()
        );
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(loaded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
    }
}

pub(crate) fn kinship_recognition_and_decoding_refuse_near_misses() {
    let text = "Kinship — At the beginning of your upkeep, you may look at the top card of your library. If it shares a creature type with this creature, you may reveal it. If you do, you gain 4 life.";
    let rules = default_ruleset().unwrap();
    let source = |text: &str| {
        serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-000000009072", "name": "Generic Kinship Decoder", "layout": "normal", "type_line": "Creature — Wizard", "power": "1", "toughness": "2", "oracle_text": text }).to_string()
    };
    for mutant in [
        text.replace("your upkeep", "each upkeep"),
        text.replace("creature type", "card type"),
        text.replace("this creature", "another creature"),
        text.replace("you may reveal it", "you reveal it"),
        text.replace("If you do", "If you don't"),
    ] {
        assert!(
            crate::compile_oracle_fixture(&source(&mutant), &rules).is_err(),
            "{mutant}"
        );
    }
    let card = crate::compile_oracle_fixture(&source(text), &rules).unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let id = catalog.abilities[0].programs.resolution.unwrap().index() as usize;
    for index in [2, 4, 6, 9, 13] {
        let mut mutant = catalog.clone();
        mutant.programs[id].operations.remove(index);
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!report.is_complete(), "missing kinship instruction {index}");
    }
}

pub(crate) fn assert_foundation() {
    kinship_payoffs_compile_as_typed_programs();
    kinship_recognition_and_decoding_refuse_near_misses();
}
