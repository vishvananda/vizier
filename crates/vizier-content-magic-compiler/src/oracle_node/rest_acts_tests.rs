//! Instructions that reveal, keep a number or read a finished count, with the
//! near misses that keep their refusals.
use super::CompilePath;
use super::tests::{audit, probe_source};
use vizier_rules::{Operation, Program, ProposalKind, SelectorKind, choice_prefix};

/// The program of a one-ability card, checked with its catalog.
fn program(type_line: &str, oracle_text: &str) -> Program {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, oracle_text);
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

fn refused(type_line: &str, oracle_text: &str) -> bool {
    !audit(type_line, oracle_text).is_empty()
}

fn selects(program: &Program, wanted: SelectorKind) -> bool {
    program.operations.iter().any(
        |operation| matches!(operation, Operation::Select { selector, .. } if *selector == wanted),
    )
}

#[test]
fn a_reveal_until_a_card_takes_the_cards_above_it() {
    let program = program(
        "Sorcery",
        "Reveal cards from the top of your library until you reveal a nonland card, then put all cards revealed this way into your hand.",
    );
    assert!(selects(&program, SelectorKind::TopObjectsThroughMatch));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            ..
        }
    )));
}

#[test]
fn a_chosen_source_is_held_for_the_prevention_that_follows() {
    let program = program(
        "Instant",
        "Prevent all damage a source of your choice would deal this turn.",
    );
    assert!(choice_prefix::staged_sequence(&program));
}

/// The pause of this choice is rebuilt from the start of the program, so no
/// earlier effect can precede it.
#[test]
fn a_source_choice_after_an_effect_has_no_rebuild() {
    assert!(refused(
        "Instant",
        "You gain 3 life. Prevent all damage a source of your choice would deal this turn.",
    ));
}

#[test]
fn a_number_of_cards_from_a_hand_stays_and_the_rest_are_discarded() {
    program(
        "Sorcery",
        "Draw four cards, then choose two cards in your hand and discard the rest.",
    );
}

#[test]
fn a_repeat_of_a_computed_number_keeps_its_refusal() {
    assert!(refused(
        "Creature — Phyrexian Cleric",
        "When this creature enters, incubate 3 X times, where X is the number of creatures you control.",
    ));
}
