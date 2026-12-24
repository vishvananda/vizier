use super::*;
use crate::oracle_node::CompilePath;

fn effect() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind": "GameEffect", "args": {
            "effect": {"kind":"Term", "args": {"family":"GameEffect", "form":"DefendingPlayersChooseCreaturesToDefendAttackersAtRandom", "operands":[]}},
            "until": "EndOfTurn"
        }
    })).unwrap()
}

#[test]
fn random_block_assignment_normal_program_and_catalog() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"9cf44db4-627a-4197-9588-6da72e41f03d","name":"Camouflage","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Cast this spell only during your declare attackers step.\nThis turn, instead of declaring blockers, each defending player chooses any number of creatures they control and divides them into a number of piles equal to the number of attacking creatures for whom that player is the defending player. Creatures those players control that can block additional creatures may likewise be put into additional piles. Assign each pile to a different one of those attacking creatures at random. Each creature in a pile that can block the creature that pile is assigned to does so. (Piles can be empty.)"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [condition, spell] = card.abilities.as_slice() else {
        panic!("casting condition and spell")
    };
    assert_eq!(condition.mechanic_id, "casting.condition");
    let program = spell.program.clone();
    assert!(
        matches!(program.operations.as_slice(), [Operation::ApplyAction {kind: ActionKind::CreateRandomPileBlockDeclarationReplacement, inputs, continuation_slot: None, item_bound: 1}, Operation::Return] if inputs == &program.parameters && inputs[0].value_type == ValueType::Player)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(
        catalog
            .abilities
            .iter()
            .filter_map(|ability| ability.programs.resolution)
            .any(|id| catalog.program(id) == Some(&program))
    );
}

#[test]
fn random_block_assignment_rejects_other_operands_and_duration() {
    let mut wrong_duration = effect();
    if let ir::Operation::GameEffect { until, .. } = &mut wrong_duration {
        *until = ir::Duration::EndOfCombat;
    } else {
        panic!("game effect");
    }
    let mut wrong_term = effect();
    if let ir::Operation::GameEffect { effect, .. } = &mut wrong_term {
        if let ir::Operand::Term { form, .. } = effect.as_mut() {
            *form = "Other".into();
        } else {
            panic!("term");
        }
    } else {
        panic!("game effect");
    }
    let mut wrong_operands = effect();
    if let ir::Operation::GameEffect { effect, .. } = &mut wrong_operands {
        if let ir::Operand::Term { operands, .. } = effect.as_mut() {
            operands.push(ir::Operand::Object(ir::ObjectRef::Source));
        } else {
            panic!("term");
        }
    } else {
        panic!("game effect");
    }
    for operation in [wrong_duration, wrong_term, wrong_operands] {
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        assert!(lower_operation(&mut Lowering::default(), &mut scope, &operation).is_err());
    }
}
