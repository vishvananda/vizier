//! Conditions that are part of a trigger event (rules 603.2 and 603.2e).

use vizier_rules::ProgramKind;

use super::CompilePath;
use super::tests::probe_source;

/// The kind of the first ability's condition program, after catalog checks.
fn condition_kind(text: &str) -> Option<ProgramKind> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source("Creature", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let kind = card.abilities[0]
        .condition_program
        .as_ref()
        .map(|program| program.kind);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    kind
}

#[test]
fn an_event_condition_is_tested_at_the_event_only() {
    for text in [
        "Whenever you cast a spell during an opponent's turn, draw a card.",
        "Whenever you cast your first spell during each opponent's turn, draw a card.",
        "When this creature dies during your turn, investigate.",
        "Whenever you attack while creatures you control have total power 8 or greater, target creature can't block this turn.",
        "Whenever this creature attacks or blocks while you control a Dinosaur, this creature gets +1/+1 until end of turn.",
        // Neither event changes the part of the turn or who is monarch.
        "When this creature dies during combat, you gain 1 life.",
        "Whenever a nontoken creature you control enters during combat, draw a card.",
        "Whenever you tap a land for mana while you're the monarch, add an additional one mana of any color.",
    ] {
        assert_eq!(
            condition_kind(text),
            Some(ProgramKind::TriggerEventCondition),
            "{text}"
        );
    }
}

#[test]
fn an_event_condition_is_tested_before_a_use_is_spent() {
    // Rule 603.2h: the engine tests the condition as it observes the event.
    let text = "Whenever you cast a spell during an opponent's turn, draw a card. This ability triggers only once each turn.";
    assert_eq!(
        condition_kind(text),
        Some(ProgramKind::TriggerEventCondition),
        "{text}"
    );
}
