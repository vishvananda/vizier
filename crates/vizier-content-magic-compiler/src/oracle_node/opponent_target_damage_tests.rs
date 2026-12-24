use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::{Operation, ProposalKind};

#[test]
fn opponent_target_damage_compiles_and_links() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"638eeb16-9e0e-4cc6-b97e-8ff0df81ca58",
        "name":"Cuombajj Witches", "layout":"normal", "mana_cost":"{B}{B}",
        "type_line":"Creature — Human Wizard", "power":"1", "toughness":"3",
        "oracle_text":"{T}: This creature deals 1 damage to any target and 1 damage to any target of an opponent's choice."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(matches!(ability.spec.targets.as_slice(), [first, second]
        if first.chooser == crate::TargetChooser::AbilityController
            && second.chooser == crate::TargetChooser::OpponentChosenByAbilityController
            && first.predicate == crate::TargetSpecPredicate::Any
            && second.predicate == crate::TargetSpecPredicate::Any));
    let program = &ability.program;
    assert!(matches!(program.operations.as_slice(), [
        Operation::ValidateTarget { target: first, target_spec: 1 },
        Operation::ValidateTarget { target: second, target_spec: 1 },
        Operation::ConstInt { out: amount, value: 1 },
        Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: a },
        Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: b },
        Operation::Return,
    ] if program.parameters.as_slice() == [*first, *second]
        && a.as_slice() == [*first, *amount] && b.as_slice() == [*second, *amount]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(catalog.abilities[0].targets.len(), 2);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn opponent_chooser_requires_the_deployed_damage_contract() {
    let mut emitter = super::super::emit::Emitter::default();
    let first = emitter.target(ValueType::Target);
    let second = emitter.target(ValueType::Target);
    emitter.push(Operation::ValidateTarget {
        target: first,
        target_spec: 1,
    });
    emitter.push(Operation::ValidateTarget {
        target: second,
        target_spec: 2,
    });
    emitter.begin_body();
    assert!(!emitter.opponent_target_damage(second, first, 1));
    emitter.push(Operation::ConstInt {
        out: vizier_rules::Register::new(2, ValueType::Int),
        value: 1,
    });
    assert!(!emitter.opponent_target_damage(first, second, 1));
}

#[test]
fn source_damage_history_selects_opponents_and_planeswalkers() {
    use vizier_rules::{IterationAuthority, SelectorKind, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"19348c1e-b683-4d2c-b4eb-82e538b314b0",
        "name":"The Fallen", "layout":"normal", "mana_cost":"{1}{B}{B}{B}",
        "type_line":"Creature — Zombie", "power":"2", "toughness":"3",
        "oracle_text":"At the beginning of your upkeep, this creature deals 1 damage to each opponent and planeswalker it has dealt damage to this game."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = &card.abilities[0].program;
    let [source, controller] = program.parameters.as_slice() else {
        panic!("expected source and controller")
    };
    assert_eq!(source.value_type, ValueType::Object);
    assert_eq!(controller.value_type, ValueType::Player);
    let mut selected = None;
    let mut damaged = false;
    for operation in &program.operations {
        if let Operation::Select {
            out,
            selector: SelectorKind::TargetsDamagedBySource,
            inputs,
            ..
        } = operation
        {
            assert_eq!(inputs.as_slice(), &[*source, *controller]);
            selected = Some(*out);
        }
        if let Operation::Simultaneous { operations, .. } = operation {
            damaged = true;
            assert!(
                matches!(operations.as_slice(), [Operation::ForEach { collection, item, authority: IterationAuthority::FiniteCollection, operations, .. }]
                if Some(*collection) == selected && matches!(operations.as_slice(), [Operation::ProposeEvent { kind: ProposalKind::Damage, inputs }] if inputs[0] == *item))
            );
        }
    }
    assert!(selected.is_some() && damaged);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert_eq!(catalog.abilities.len(), 1);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_damage_history_requires_bound_recipient_and_game_window() {
    use super::super::{ir, players};
    let mut value = serde_json::json!({"kind":"Intersection","args":[
        {"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        {"kind":"Matching","args":{"binding":0,"condition":{"kind":"Compare","args":{
            "left":{"kind":"EventHistory","args":{"event":{"Damage":{
                "sources":{"kind":"SameObject","args":{"kind":"Source"}},
                "source_kind":"Permanent","recipients":{"Players":{"kind":"One","args":{"kind":"Bound","args":0}}},
                "kind":"Any","grouping":"SourceRecipient","subject":"Recipient"}},
                "measure":"Occurrences","window":"ThisGame"}},
            "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}}}}]
    });
    let parse = |value| serde_json::from_value::<ir::PlayerSet>(value).unwrap();
    assert!(players::opponents_damaged_by_source(&parse(value.clone())));
    value["args"][1]["args"]["condition"]["args"]["left"]["args"]["window"] = "ThisTurn".into();
    assert!(!players::opponents_damaged_by_source(&parse(value.clone())));
    value["args"][1]["args"]["condition"]["args"]["left"]["args"]["window"] = "ThisGame".into();
    value["args"][1]["args"]["binding"] = 1.into();
    assert!(!players::opponents_damaged_by_source(&parse(value)));
}
