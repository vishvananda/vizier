//! An intervening "if" about one object, through the shared predicate.

use vizier_rules::{IntegerComparison, ObjectPredicate, Operation, ProgramKind};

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

fn admitted(type_line: &str, text: &str) -> crate::CompiledCard {
    let (path, card) = compiled(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    card.unwrap_or_else(|| panic!("{text}"))
}

fn condition_predicate(card: &crate::CompiledCard) -> Option<&ObjectPredicate> {
    let program = card.abilities[0].condition_program.as_ref()?;
    assert_eq!(program.kind, ProgramKind::TriggerCondition);
    program.operations.iter().find_map(|operation| {
        if let Operation::SelectMatching { predicate, .. } = operation {
            Some(predicate)
        } else {
            None
        }
    })
}

#[test]
fn a_test_on_the_source_becomes_a_program_that_runs_at_both_checks() {
    let card = admitted(
        "Creature — Elemental",
        "Whenever you cast a red spell, if this creature has fewer than three +1/+1 counters on it, put a +1/+1 counter on this creature.",
    );
    assert!(matches!(
        condition_predicate(&card),
        Some(ObjectPredicate::CounterCount { value: 3, .. })
    ));
    let card = admitted(
        "Creature — Elemental",
        "Whenever this creature attacks, if its power is 6 or greater, draw a card.",
    );
    assert!(matches!(
        condition_predicate(&card),
        Some(ObjectPredicate::Compare {
            comparison: IntegerComparison::GreaterThanOrEqual,
            value: 6,
            ..
        })
    ));
}

#[test]
fn a_test_on_the_departed_object_joins_the_event_filter() {
    let card = admitted(
        "Enchantment",
        "Whenever a creature dies, if it had a -1/-1 counter on it, you gain 1 life.",
    );
    assert!(card.abilities[0].condition_program.is_none());
    let plain = admitted("Enchantment", "Whenever a creature dies, you gain 1 life.");
    let filter = |card: &crate::CompiledCard| {
        card.abilities[0]
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .object_filter
            .clone()
    };
    assert_ne!(filter(&card), filter(&plain));
}

#[test]
fn a_test_that_last_known_information_cannot_answer_is_refused() {
    // The departed snapshot keeps no block.
    let text = "Whenever a blocked creature you control dies, you gain 1 life.";
    let (_, card) = compiled("Enchantment", text);
    assert!(card.is_none(), "{text}");
}

/// Rule 603.10a: the departed snapshot keeps what was attached.
#[test]
fn a_departed_creature_answers_whether_it_was_enchanted() {
    admitted(
        "Enchantment",
        "Whenever a creature dies, if it was enchanted, you gain 1 life.",
    );
}
