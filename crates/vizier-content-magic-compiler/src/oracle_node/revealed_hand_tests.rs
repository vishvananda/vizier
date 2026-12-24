use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::{ObjectPredicate, QueryKind, SelectorKind};

#[test]
fn revealed_hand_color_damage_normal_path() {
    let text = "Target player reveals their hand. Node Probe deals damage to that player equal to the number of white cards in their hand.";
    let source = crate::oracle_node::tests::probe_source("Sorcery", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        crate::oracle_node::tests::audit("Sorcery", text)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    let ops = &ability.program.operations;
    let cards = ops
        .iter()
        .find_map(|op| {
            if let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegion,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("hand selection");
    assert!(ops.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::Reveal, inputs } if inputs.first() == Some(&cards))));
    let matching = ops
        .iter()
        .find_map(|op| {
            if let Operation::SelectMatching {
                out,
                objects,
                predicate: ObjectPredicate::Colors(colors),
                ..
            } = op
            {
                (*objects == cards && *colors == crate::ManaColor::White.runtime_bit())
                    .then_some(*out)
            } else {
                None
            }
        })
        .expect("filter the revealed cards");
    let amount = ops
        .iter()
        .find_map(|op| {
            if let Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } = op
            {
                (inputs.as_slice() == [matching]).then_some(*out)
            } else {
                None
            }
        })
        .expect("count the matching cards");
    assert!(ops.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs.get(1) == Some(&amount))));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn revealed_hand_count_refuses_a_different_owner() {
    let mut scope = Scope::default();
    let first = scope.emitter.parameter(ValueType::Player);
    let second = scope.emitter.parameter(ValueType::Player);
    let cards = scope.emitter.parameter(ValueType::ObjectSet);
    scope.bindings.bind_target(0, 0, first, false);
    scope.bindings.bind_target(1, 0, second, false);
    scope.revealed_hand = Some((first, cards));
    let count: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{
        "kind":"Zone","args":{"scope":{"Players":{"players":{"kind":"One","args":{"kind":"Target","args":{"slot":1,"index":0}}},"zone":"Hand"}},
        "kind":"Card","filter":{"kind":"Color","args":"White"}}}})).unwrap();
    assert!(values::nonnegative(&mut Lowering::default(), &mut scope, &count).is_err());
    assert!(values::nonnegative(&mut Lowering::default(), &mut scope, &count).is_err());
}
