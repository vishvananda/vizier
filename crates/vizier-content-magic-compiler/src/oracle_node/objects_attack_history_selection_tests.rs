use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, Operation, QueryKind};

fn objects() -> serde_json::Value {
    serde_json::json!({"kind":"Zone","args":{
        "scope":{"Shared":"Battlefield"},"kind":"Permanent",
        "filter":{"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Not","args":{"kind":"Tapped"}},
            {"kind":"Not","args":{"kind":"AllOf","args":[
                {"kind":"State","args":"CouldntAttack"},
                {"kind":"CardType","args":"Creature"}
            ]}},
            {"kind":"Condition","args":{"kind":"Not","args":{
                "kind":"Compare","args":{
                    "left":{"kind":"EventHistory","args":{
                        "event":{"Object":{"event":"Attacks","objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},
                        "window":"ThisTurn","measure":"Occurrences"
                    }},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}
                }
            }}}
        ]}
    }})
}

#[test]
fn historical_selection_keeps_candidate_and_turn_window() {
    let value = objects();
    let parsed: ir::ObjectSet = serde_json::from_value(value.clone()).unwrap();
    let (selection, conditions) = global_attack_history_selection(&parsed).unwrap();
    assert_eq!(selection.tapped, Some(false));
    assert_eq!(
        conditions,
        vec![
            crate::EffectCondition::ObjectCouldAttackThisTurn,
            crate::EffectCondition::ObjectDidNotAttackThisTurn
        ]
    );
    for (path, replacement) in [
        (
            "/args/filter/args/3/args/args/args/left/args/window",
            serde_json::json!("ThisCombat"),
        ),
        (
            "/args/filter/args/3/args/args/args/left/args/event/Object/objects/args/kind",
            serde_json::json!("Source"),
        ),
        (
            "/args/filter/args/3/args/args/args/test/args/value/args",
            serde_json::json!(2),
        ),
    ] {
        let mut changed = value.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let parsed: ir::ObjectSet = serde_json::from_value(changed).unwrap();
        assert!(global_attack_history_selection(&parsed).is_none(), "{path}");
    }
}

#[test]
fn end_step_historical_destruction_compiles_to_typed_program() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"307813c5-c3a8-46c5-8ed4-3b244dd169dc", "name":"Season of the Witch",
            "layout":"normal", "mana_cost":"{B}{B}{B}", "type_line":"Enchantment",
            "oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay 2 life.\nAt the beginning of the end step, destroy all untapped creatures that didn't attack this turn, except for creatures that couldn't attack."
        })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, compiled) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = compiled.unwrap();
    let trigger = card.abilities[1].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::StepOrPhase);
    assert_eq!(trigger.step, Some(crate::TriggerStep::End));
    assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
    let program = &card.abilities[1].program;
    assert!(program.parameters.is_empty());
    let operations = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::ForEach { operations, .. } = op {
                Some(operations)
            } else {
                None
            }
        })
        .unwrap();
    assert!(
        matches!(operations.as_slice(), [Operation::Query { kind: QueryKind::ObjectCouldAttackThisTurn, .. }, Operation::If { then_operations, .. }] if matches!(then_operations.as_slice(), [Operation::Query { kind: QueryKind::ObjectAttackedThisTurn, .. }, Operation::If { else_operations, .. }] if else_operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::DestroyObject, .. }))))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
