//! Resolutions that wait more than once (rules 608.2c and 608.2d). Each
//! accepted program is checked against the one rule that the engine reads.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};
use vizier_rules::{ActionKind, Operation, Program, choice_prefix};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f104",
        "name": "Decision Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

/// The program of the card's one ability, from a catalog that validates.
fn program(type_line: &str, text: &str) -> Program {
    let rules = default_ruleset().unwrap();
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    program
}

/// The actions that the program waits at, in order. A payment or a yes or no
/// question has no action.
fn waits(program: &Program) -> Vec<Option<ActionKind>> {
    choice_prefix::waiting_positions(program)
        .unwrap()
        .iter()
        .map(|position| {
            let block = *position.blocks(program).unwrap().last().unwrap();
            let Operation::ApplyAction { kind, .. } = &block[position.at] else {
                return None;
            };
            Some(*kind)
        })
        .collect()
}

/// A choice among instructions is an answer, then each instruction under its
/// number (rule 608.2d).
#[test]
fn a_choice_among_instructions_is_an_answer() {
    let program = program(
        "Creature — Elf",
        "When this creature enters, create a Food token or a Treasure token.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert_eq!(waits(&program), [None], "{program:?}");
}

/// An option that a player may be unable to take is refused (rule 608.2d).
#[test]
fn an_option_that_can_be_impossible_is_refused() {
    let rules = default_ruleset().unwrap();
    let text = "When this creature enters, you may discard a card or pay {2}. When you do, you gain 2 life.";
    assert!(
        OracleGrammarCompiler::shared()
            .unwrap()
            .compile(&source("Creature — Elf", text), &rules)
            .is_err()
    );
}

/// "You may exile it. When you do, ..." commits the exile, then reads its
/// receipt (rules 603.12 and 608.2c).
#[test]
fn an_optional_exile_is_committed_before_its_reflexive_trigger() {
    let rules = default_ruleset().unwrap();
    let text = "When this creature dies, you may exile it. When you do, return target creature card from your graveyard to your hand.";
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source("Creature — Zombie", text), &rules)
        .unwrap_or_else(|coverage| panic!("{text}: {coverage:?}"));
    let program = &card.abilities[0].program;
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ProposeEventWithResult { .. })),
        "{program:?}"
    );
}

/// The pause at the second card choice records the first card (rule 608.2h).
#[test]
fn a_second_card_choice_records_the_first() {
    let program = program(
        "Instant",
        "Mill four cards, then return a creature card and a land card from your graveyard to your hand.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    let selection = Some(ActionKind::ObjectSelection);
    assert_eq!(waits(&program), [selection, selection], "{program:?}");
    let positions = choice_prefix::waiting_positions(&program).unwrap();
    let first = choice_prefix::staged_choice(&program, &positions[0]).unwrap();
    assert!(first.selections.is_empty());
    let second = choice_prefix::staged_choice(&program, &positions[1]).unwrap();
    assert_eq!(second.selections.len(), 1);
}

/// "You may X" where X waits is two pauses: a yes or no, then X (rule 603.5).
#[test]
fn a_may_that_waits_asks_first() {
    let program = program(
        "Creature — Dragon",
        "When this creature enters, you may have target opponent discard a card.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert_eq!(
        waits(&program),
        [None, Some(ActionKind::DiscardChosen)],
        "{program:?}"
    );
}

/// The reflexive trigger is under the yes or no, after the discard
/// (rule 603.12).
#[test]
fn a_may_with_a_reflexive_trigger_asks_first() {
    let program = program(
        "Creature — Dragon",
        "When this creature enters, you may discard a card. When you do, this creature deals 2 damage to any target.",
    );
    assert!(choice_prefix::staged_sequence(&program), "{program:?}");
    assert_eq!(
        waits(&program),
        [None, Some(ActionKind::DiscardChosen)],
        "{program:?}"
    );
}
