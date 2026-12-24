use super::*;

fn selection() -> serde_json::Value {
    serde_json::json!({"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
        {"kind":"CardType","args":"Creature"},
        {"kind":"Not","args":{"kind":"Subtype","args":"Wall"}},
        {"kind":"Not","args":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"Not","args":{"kind":"State","args":"ControlledSinceTurnBegan"}}]}},
        {"kind":"Condition","args":{"kind":"Not","args":{"kind":"Compare","args":{"left":{"kind":"EventHistory","args":{"event":{"Object":{"event":"Attacks","objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},"measure":"Occurrences","window":"ThisCombat"}},"test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}}}},
        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}},
        {"kind":"Not","args":{"kind":"Tapped"}}
    ]}}})
}

#[test]
fn declaration_selection_requires_its_distinct_operands() {
    let parse = |value| serde_json::from_value::<ir::ObjectSet>(value).unwrap();
    let (selector, conditions) = declaration_nonattackers(&parse(selection())).unwrap();
    assert_eq!(selector.excluded_subtypes, ["Wall"]);
    assert_eq!(selector.tapped, Some(false));
    assert_eq!(conditions.len(), 2);
    for index in 0..6 {
        let mut wrong = selection();
        wrong["args"]["filter"]["args"]
            .as_array_mut()
            .unwrap()
            .remove(index);
        assert!(declaration_nonattackers(&parse(wrong)).is_none());
    }
    let mut wrong = selection();
    wrong["args"]["filter"]["args"][3]["args"]["args"]["args"]["left"]["args"]["window"] =
        "ThisTurn".into();
    assert!(declaration_nonattackers(&parse(wrong)).is_none());
}

#[test]
fn declaration_nonattackers_compile_and_bind_observed_group() {
    use super::super::CompilePath;
    fn queries(operations: &[Operation], found: &mut Vec<vizier_rules::QueryKind>) {
        for operation in operations {
            if let Operation::Query { kind, .. } = operation {
                found.push(*kind);
            } else if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                queries(then_operations, found);
                queries(else_operations, found);
            } else if let Operation::ForEach { operations, .. } = operation {
                queries(operations, found);
            }
        }
    }
    let source = super::super::tests::probe_source(
        "Enchantment",
        "Whenever a player attacks with one or more creatures, destroy all untapped non-Wall creatures that player controls that didn't attack, except for creatures the player hasn't controlled continuously since the beginning of the turn.",
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::ObjectSet
        ]
    );
    let mut found = Vec::new();
    queries(&program.operations, &mut found);
    assert!(found.contains(&vizier_rules::QueryKind::ObjectInSet));
    assert!(found.contains(&vizier_rules::QueryKind::ObjectContinuouslyControlledBySinceTurnStart));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        vizier_content_magic::destroys_nonattackers_from_observed_group(
            &catalog,
            &catalog.abilities[0]
        )
    );
}
