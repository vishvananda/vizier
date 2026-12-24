use super::CompilePath;
use vizier_rules::{CaptureKind, ContributionKind, IntegerComparison, Operation, ValueType};

#[test]
fn chaos_lord_lowers_parity_control_and_entry_history() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"16d0aea2-4ca4-4a9d-8674-2863e085f514", "name":"Chaos Lord",
        "layout":"normal", "mana_cost":"{4}{R}{R}{R}", "type_line":"Creature — Human",
        "oracle_text":"First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.",
        "power":"7", "toughness":"7", "keywords":["First strike"]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let trigger = &card.abilities[0];
    assert_eq!(
        trigger.spec.targets[0].predicate,
        crate::TargetSpecPredicate::OpponentPlayer
    );
    assert!(trigger.program.operations.iter().any(|op| matches!(
        op,
        Operation::CompareInt {
            comparison: IntegerComparison::Equal,
            ..
        }
    )));
    assert!(
        trigger
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::If { .. }))
    );
    let contribution = &trigger.continuous_programs[0];
    assert!(matches!(contribution.captures.as_slice(), [source, player]
        if source.kind == CaptureKind::SourceAtCreation && source.value_type == ValueType::Object
            && player.kind == CaptureKind::ChosenValue && player.value_type == ValueType::Target));
    assert!(contribution.operations.iter().any(|op| matches!(
        op,
        Operation::EmitContribution {
            kind: ContributionKind::SetControllerToCapturedPlayer,
            ..
        }
    )));
    assert!(matches!(
        crate::decode_static_operation(contribution),
        Ok(crate::StaticOperation::SetCapturedController { .. })
    ));
    assert_eq!(
        crate::decode_static_operation(&card.abilities[1].program),
        Ok(crate::StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_history_keeps_the_event_and_subject_operands() {
    use oracle_ir_grammar::model::ir;
    let mut condition: ir::Condition = serde_json::from_value(serde_json::json!({
        "kind":"Not", "args":{"kind":"ObjectMatches", "args":{
            "object":{"kind":"Source"}, "filter":{"kind":"Condition", "args":{
                "kind":"Compare", "args":{"left":{"kind":"EventHistory", "args":{
                    "event":{"ZoneChange":{"from":null,"to":"Battlefield","objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},
                    "window":"ThisTurn", "measure":"Occurrences"}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}
            }}
        }}
    })).unwrap();
    assert!(super::turn_history::source_did_not_enter(&condition));
    if let ir::Condition::Not(inner) = &mut condition
        && let ir::Condition::ObjectMatches { object, .. } = inner.as_mut()
    {
        *object = ir::ObjectRef::Candidate;
    }
    assert!(!super::turn_history::source_did_not_enter(&condition));
}
