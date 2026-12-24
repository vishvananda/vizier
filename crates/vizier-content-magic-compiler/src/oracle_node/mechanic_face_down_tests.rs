//! Face-down special action costs through node lowering.

use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, Operation};

#[test]
fn megamorph_costs_keep_the_complete_payment_and_counter_action() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (cost, toughness) in [
        ("{5}", "5"),
        ("{2}{R/G}", "5"),
        ("{X}{2}{U}", "5"),
        ("{0}", "0"),
    ] {
        let text = format!("Megamorph {cost}");
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000a138",
            "name":"Generic Megamorph Subject", "layout":"normal", "mana_cost":"{7}",
            "type_line":"Creature — Beast", "oracle_text":text, "power":"4",
            "toughness":toughness, "keywords":["Megamorph"]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{cost}: {result:?}");
        let card = result.unwrap();
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::TurnSourceFaceUpWithPlusOneCounter,
                        ..
                    }
                ))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let cost_id = catalog.abilities[0]
            .activation
            .as_ref()
            .unwrap()
            .mana_cost
            .unwrap();
        let parsed = crate::source::parse_mana_cost(cost).unwrap();
        let expected = crate::catalog_builder::parse_mana_cost(&parsed).unwrap();
        assert_eq!(catalog.cost(cost_id), Some(&expected));
    }
}

#[test]
fn megamorph_refuses_extra_cost_parts_and_parameters() {
    let base = serde_json::json!({"kind":"Mechanic", "args":{
        "mechanic":"Megamorph", "cost":{"parts":[{"Mana":["X",{"Color":"Blue"}]}]},
        "amount":null, "filter":null
    }});
    let lower = |value| {
        let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(value).unwrap();
        super::super::frame::lower_ability(
            &mut super::super::context::Lowering::default(),
            &ability,
        )
    };
    assert!(lower(base.clone()).is_ok());
    let mut mixed = base.clone();
    mixed["args"]["cost"]["parts"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("TapSymbol"));
    assert!(lower(mixed).is_err());
    let mut amount = base.clone();
    amount["args"]["amount"] = serde_json::json!({"kind":"Constant","args":1});
    assert!(lower(amount).is_err());
    let mut filter = base;
    filter["args"]["filter"] = serde_json::json!({"kind":"Any"});
    assert!(lower(filter).is_err());
}
