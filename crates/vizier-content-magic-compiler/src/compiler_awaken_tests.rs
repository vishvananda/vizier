use super::*;
use crate::OracleGrammarCompiler;

fn source(body: &str, keyword: &str) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007113", "name":"Generic Awaken Spell", "layout":"normal", "mana_cost":"{U}", "type_line":"Instant", "oracle_text":format!("{body}\n{keyword}"), "keywords":["Awaken"]}).to_string()
}

#[test]
fn awaken_casting_forms_and_artifact_rules_text_roundtrip() {
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for body in [
        "Draw two cards.",
        "Counter target spell.",
        "Return target creature to its owner's hand.",
        "Destroy target creature or planeswalker.",
    ] {
        for amount in [0, 3, 4, 6] {
            let keyword = format!("Awaken {amount}—{{4}}{{U}}{{U}}");
            let input = source(body, &keyword);
            let compiled = grammar
                .compile_json_line(&input, &ruleset)
                .expect("generic Awaken");
            let choice = compiled.abilities[0].spec.mode_choice.as_ref().unwrap();
            assert_eq!(choice.extension.awaken.as_ref().unwrap().amount, amount);
            assert_eq!(
                choice.modes[1].targets.len(),
                choice.modes[0].targets.len() + 1
            );
            assert!(
                compiled.abilities[0].modes[1]
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::Awaken,
                            ..
                        }
                    ))
            );
            assert!(
                !compiled.abilities[0].modes[0]
                    .program
                    .operations
                    .iter()
                    .any(|operation| matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::Awaken,
                            ..
                        }
                    ))
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = grammar
                .compile_cardpack_artifact(&input, &evidence)
                .unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let awaken = loaded.catalog.abilities[0]
                .mode_choice
                .as_ref()
                .unwrap()
                .awaken
                .as_ref()
                .unwrap();
            assert_eq!(awaken.amount, amount);
            assert_eq!(
                loaded.catalog.cost(awaken.mana_cost).unwrap().symbols.len(),
                3
            );
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&loaded.catalog).unwrap(),
                format!("{body}\n{keyword}")
            );
        }
    }
}

#[test]
fn awaken_refuses_missing_duplicate_and_malformed_costs() {
    let ruleset = crate::default_ruleset().unwrap();
    let grammar = OracleGrammarCompiler::shared().unwrap();
    for line in [
        "",
        "Awaken",
        "Awaken 3",
        "Awaken three—{U}",
        "Awaken -3—{U}",
        "Awaken 3—U",
        "Awaken 3—{U}, pay 1 life",
        "Awaken 3—{U}\nAwaken 4—{U}",
    ] {
        assert!(
            grammar
                .compile_json_line(&source("Draw a card.", line), &ruleset)
                .is_err(),
            "{line}"
        );
    }
}

#[test]
fn awaken_rendering_refuses_a_cost_form_whose_program_disagrees() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_json_line(&source("Draw a card.", "Awaken 4—{3}{U}"), &ruleset)
        .unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
    let mut catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let choice = catalog.abilities[0].mode_choice.as_mut().unwrap();
    choice.awaken.as_mut().unwrap().amount = 5;
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        !rendered.is_complete(),
        "printed amount must agree with executable action"
    );
}
