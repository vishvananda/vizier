//! The shared condition program of an intervening "if".

use vizier_rules::{Operation, Program, ProgramKind, ValueType};

use super::CompilePath;
use super::tests::probe_source;

fn compiled(type_line: &str, text: &str) -> (CompilePath, Option<crate::CompiledCard>) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok();
    if let Some(card) = &card {
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    (path, card)
}

fn condition(type_line: &str, text: &str) -> Program {
    let (path, card) = compiled(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.unwrap_or_else(|| panic!("{text}"));
    let program = card.abilities[0]
        .condition_program
        .clone()
        .unwrap_or_else(|| panic!("no condition program: {text}"));
    assert_eq!(program.kind, ProgramKind::TriggerCondition);
    program
}

/// The number of ways the program accepts, and its deepest nesting.
fn shape(operations: &[Operation]) -> (usize, usize) {
    operations
        .iter()
        .fold((0, 0), |(accepts, depth), operation| {
            let (inner, nested) = if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                let then = shape(then_operations);
                let other = shape(else_operations);
                (then.0 + other.0, 1 + then.1.max(other.1))
            } else if let Operation::ForEach { operations, .. } = operation {
                let body = shape(operations);
                (body.0, 1 + body.1)
            } else {
                (usize::from(matches!(operation, Operation::Return)), 0)
            };
            (accepts + inner, depth.max(nested))
        })
}

fn parameters(program: &Program) -> Vec<ValueType> {
    program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type)
        .collect()
}

#[test]
fn every_part_of_a_conjunction_guards_one_acceptance() {
    let program = condition(
        "Creature — Spirit",
        "When this creature enters, if you control an artifact and an enchantment, you gain 1 life.",
    );
    assert_eq!(shape(&program.operations), (1, 2));
    assert_eq!(parameters(&program), [ValueType::Player]);
    assert!(matches!(
        program.operations.last(),
        Some(Operation::Fail { .. })
    ));
}

#[test]
fn each_alternative_accepts_on_its_own() {
    let program = condition(
        "Creature — Camel",
        "When this creature enters, if you control a Desert or there is a Desert card in your graveyard, you gain 1 life.",
    );
    assert_eq!(shape(&program.operations), (2, 1));
}

#[test]
fn some_opponent_is_a_loop_that_accepts_inside() {
    let program = condition(
        "Creature — Turtle",
        "When this creature enters, if an opponent controls more lands than you, you gain 1 life.",
    );
    let (accepts, _) = shape(&program.operations);
    assert_eq!(accepts, 1);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ForEach { .. }))
    );
    assert!(matches!(
        program.operations.last(),
        Some(Operation::Fail { .. })
    ));
}

#[test]
fn a_source_test_beside_a_player_test_binds_both() {
    let program = condition(
        "Creature — Elf Warrior",
        "At the beginning of your end step, if there is an Elf card in your graveyard and this creature has a -1/-1 counter on it, you gain 1 life.",
    );
    assert_eq!(parameters(&program), [ValueType::Object, ValueType::Player]);
    assert_eq!(shape(&program.operations), (1, 2));
}

#[test]
fn one_comparison_keeps_its_flat_program() {
    let program = condition(
        "Creature — Spirit",
        "At the beginning of your upkeep, if you control three or more artifacts, you gain 1 life.",
    );
    assert!(matches!(
        program.operations.as_slice(),
        [.., Operation::If { then_operations, else_operations, .. }, Operation::Return]
            if then_operations.is_empty()
                && matches!(else_operations.as_slice(), [Operation::Fail { .. }])
    ));
}

#[test]
fn a_committed_crime_is_one_part_of_a_condition() {
    for text in [
        "At the beginning of your end step, if you've committed a crime this turn, you gain 1 life.",
        "At the beginning of your end step, if you control an artifact and you've committed a crime this turn, you gain 1 life.",
    ] {
        let program = condition("Creature — Spirit", text);
        let debug = format!("{program:?}");
        assert!(debug.contains("kind: PlayerFact"), "{text}: {debug}");
    }
}

#[test]
fn a_part_without_an_exact_reading_refuses_the_whole_condition() {
    // The engine does not state the number of the turn.
    let text = "At the beginning of your end step, if you control an artifact and it's not the first turn of the game, you gain 1 life.";
    let audits = super::tests::audit("Creature — Spirit", text);
    assert!(
        audits.iter().any(|ability| !ability.refusals.is_empty()),
        "{text}: {audits:?}"
    );
}

/// The step observer stores "that player", so one program takes that player
/// and the source and tests both parts (rules 603.2 and 603.4).
#[test]
fn a_condition_on_that_player_and_the_source_keeps_both_parts() {
    let text = "At the beginning of each opponent's upkeep, if that player has no cards in hand and this creature has two or more +1/+1 counters on it, you gain 1 life.";
    let program = condition("Creature — Spirit", text);
    let player = vizier_content_magic::event_parameter(&program, crate::EventRole::Player)
        .unwrap_or_else(|| panic!("{text}: {program:?}"));
    assert!(program.parameters.contains(&player), "{text}: {program:?}");
    assert_eq!(program.parameters.len(), 3, "{text}: {program:?}");
    let debug = format!("{:?}", program.operations);
    assert!(
        debug.contains("CounterCount { kind: Some(PlusOnePlusOne)"),
        "{text}: {debug}"
    );
}
