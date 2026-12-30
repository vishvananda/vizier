use super::CompilePath;
use vizier_rules::{Operation, ProposalKind, QueryKind, SelectorKind, ValueType};

#[test]
fn wonderscape_sage_compiles_returned_land_filter() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "99994c36-21ec-4a28-b850-d3f2ba8b7f19",
        "name": "Wonderscape Sage", "layout": "normal", "mana_cost": "{1}{U}",
        "type_line": "Creature — Moonfolk Wizard", "power": "1", "toughness": "3",
        "keywords": ["Flying"],
        "oracle_text": "Flying\n{T}, Return a land you control to its owner's hand: Draw a card. Then discard a card unless that land had a nonbasic land type."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let mut activated = card
        .abilities
        .iter()
        .filter(|a| a.spec.activation.is_some());
    let ability = activated.next().expect("activated ability");
    assert!(activated.next().is_none());
    let program = &ability.program;
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|r| r.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Player, ValueType::Object, ValueType::Object]
    );
    let operations = &program.operations;
    let draw = operations
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
        })
        .unwrap();
    let (selected, inputs, select_index) = operations
        .iter()
        .enumerate()
        .find_map(|(i, op)| {
            if let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetWithAnySubtype,
                inputs,
                maximum: 1,
            } = op
            {
                Some((*out, inputs, i))
            } else {
                None
            }
        })
        .unwrap();
    assert!(draw < select_index);
    assert_eq!(inputs.len(), 13);
    assert!(operations.iter().any(|op| matches!(op,
        Operation::AsObjectSet { out, input } if *out == inputs[0] && *input == program.parameters[2])));
    let mut names = inputs[1..]
        .iter()
        .map(|reg| {
            operations
                .iter()
                .find_map(|op| {
                    if let Operation::ConstSubtype { out, value } = op {
                        (*out == *reg).then_some(value.as_str())
                    } else {
                        None
                    }
                })
                .unwrap()
        })
        .collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Cave",
            "Desert",
            "Gate",
            "Lair",
            "Locus",
            "Mine",
            "Planet",
            "Power-Plant",
            "Sphere",
            "Tower",
            "Town",
            "Urza's"
        ]
    );
    assert!(operations.iter().any(|op| matches!(op,
        Operation::Query { kind: QueryKind::ObjectSetSize, inputs, .. } if inputs.as_slice() == [selected])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
