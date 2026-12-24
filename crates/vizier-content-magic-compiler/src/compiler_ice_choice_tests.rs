use vizier_rules::{ActionKind, Operation};

use crate::{TargetSpecPredicate, compile_oracle_fixture, default_ruleset};

pub(crate) fn ice_vexing_arcanix_reaches_typed_card_name_compiler() {
    let source = r#"{"oracle_id":"2fd5b7e5-496c-4f6d-85e0-256afb7544d1","name":"Vexing Arcanix","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{3}, {T}: Target player chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand. Otherwise, they put it into their graveyard and this artifact deals 2 damage to them."}"#;
    let source = serde_json::from_str(source).unwrap();
    let reader = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, compiled) = reader.compile_with_path(&source, &default_ruleset().expect("ruleset"));
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let compiled = compiled.expect("Vexing Arcanix compiles");
    let ability = &compiled.abilities[0];
    assert!(matches!(
        ability.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::Player,
            ..
        }]
    ));
    assert!(ability.program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Choose {
                kind: vizier_rules::DecisionKind::NameCard,
                out: vizier_rules::Register {
                    value_type: vizier_rules::ValueType::CardName,
                    ..
                },
                continuation_slot: 0,
                maximum: 1,
                ..
            }
        )
    }));
}

pub(crate) fn ice_chromatic_armor_reaches_typed_counter_and_color_compiler() {
    let source = r#"{"oracle_id":"65b3a40e-1d2b-4b24-996f-c935414ded7d","name":"Chromatic Armor","layout":"normal","mana_cost":"{1}{W}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs this Aura enters, choose a color.\nThis Aura enters with a sleight counter on it.\nPrevent all damage that would be dealt to enchanted creature by sources of the last chosen color.\n{X}: Put a sleight counter on this Aura and choose a color. X is the number of sleight counters on this Aura."}"#;
    let card: crate::CardSource = serde_json::from_str(source).unwrap();
    let oracle = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let (path, result) = oracle.compile_with_path(&card, &rules);
    assert_eq!(
        path,
        crate::oracle_node::CompilePath::Node,
        "{:?}",
        oracle.audit_nodes(&card)
    );
    let compiled = result.unwrap();
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.activation.as_ref().is_some_and(|activation| {
                activation.variable_mana_cost_counter == Some(crate::CounterKind::Sleight)
            })
        })
        .expect("counter-defined activation");
    let operations = &ability.program.operations;
    let (counter, source) = operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            if let Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                inputs,
            } = op
            {
                Some((index, inputs[0]))
            } else {
                None
            }
        })
        .expect("counter proposal");
    let (choice, color) = operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            if let Operation::Choose {
                kind: vizier_rules::DecisionKind::Color,
                out,
                ..
            } = op
            {
                Some((index, *out))
            } else {
                None
            }
        })
        .expect("color choice");
    assert!(counter < choice);
    assert!(operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::RecordChosenValue, inputs }
            if inputs.as_slice() == [source, color])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

pub(crate) fn ice_elvish_healer_reaches_typed_conditional_prevention_compiler() {
    let source = r#"{"oracle_id":"ea46835c-9dac-4e1e-8338-ad99136f511a","name":"Elvish Healer","layout":"normal","mana_cost":"{2}{W}","type_line":"Creature — Elf Cleric","oracle_text":"{T}: Prevent the next 1 damage that would be dealt to any target this turn. If it's a green creature, prevent the next 2 damage instead.","power":"1","toughness":"2"}"#;
    let compiled = compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
        .expect("Elvish Healer compiles");
    let current = &compiled.abilities[0];
    assert!(matches!(
        current.spec.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::Any,
            ..
        }]
    ));
    let operations = &current.program.operations;
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: vizier_rules::QueryKind::TargetMatchesCharacteristics,
            ..
        }
    )));
    let Operation::If {
        then_operations,
        else_operations,
        ..
    } = &operations[operations.len() - 2]
    else {
        panic!("conditional prevention branch");
    };
    for (branch, expected) in [(then_operations, 2), (else_operations, 1)] {
        let [
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs,
                ..
            },
        ] = branch.as_slice()
        else {
            panic!("branch creates a standard prevention shield");
        };
        assert_eq!(inputs.len(), 2);
        assert_eq!((*out, *value), (inputs[1], expected));
    }
    assert!(!operations.iter().any(|operation| matches!(operation,
        Operation::ConstInt { value, .. } if *value < 0)));
}
