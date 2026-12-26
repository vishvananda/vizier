//! Instructions that follow a move, a coin, a repeated choice or a completed
//! capture.

use super::NodeCapability;
use super::tests::{audit, probe_source};
use vizier_rules::{Operation, ProposalKind, Register};

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    audit(type_line, text)
        .into_iter()
        .flat_map(|ability| ability.refusals)
        .map(|refusal| refusal.capability)
        .collect()
}

/// The triggered ability of the text, after the catalog has verified it.
fn verified(type_line: &str, text: &str) -> crate::CompiledAbility {
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    // A keyword that the text grants can add a definition of its own.
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("triggered ability")
        .clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    ability
}

fn result_moves(operations: &[Operation]) -> Vec<usize> {
    let mut found = Vec::new();
    for operation in operations {
        if let Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            inputs,
            ..
        } = operation
        {
            found.push(inputs.len());
        }
        for block in vizier_rules::register_flow::blocks(operation) {
            found.extend(result_moves(block));
        }
    }
    found
}

fn reads_register(operations: &[Operation], register: Register) -> bool {
    operations.iter().any(|operation| {
        vizier_rules::register_flow::reads(operation).contains(&register)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| reads_register(block, register))
    })
}

/// The next instruction reads the card that the move put onto the battlefield
/// (rules 608.2c and 400.7j).
#[test]
fn an_instruction_follows_the_return_of_the_event_card() {
    let text = "When this creature dies, return it to the battlefield under its owner's control and it loses all abilities.";
    let program = verified("Creature — Goblin", text).program;
    assert_eq!(
        result_moves(&program.operations),
        [5],
        "{text}: {program:?}"
    );
}

/// The entry effects and the moves of a program, in order.
fn entries_and_moves(operations: &[Operation]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for operation in operations {
        if let Operation::ApplyAction {
            kind: vizier_rules::ActionKind::EntryContinuousEffect,
            ..
        } = operation
        {
            found.push("entry effect");
        } else if let Operation::ApplyAction {
            kind: vizier_rules::ActionKind::CounteredObjectRelocation,
            ..
        } = operation
        {
            found.push("countered move");
        } else if let Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        } = operation
        {
            found.push("move");
        } else if let Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        } = operation
        {
            found.push("move with a result");
        }
        for block in vizier_rules::register_flow::blocks(operation) {
            found.extend(entries_and_moves(block));
        }
    }
    found
}

/// Rules 611.2e and 614.12: a change that the returning ability states for the
/// card applies as it enters, so no later instruction reads the new object.
#[test]
fn a_following_change_of_the_returned_card_applies_as_it_enters() {
    let text = "When this creature dies, return it to the battlefield under its owner's control with a +1/+1 counter on it. It loses all abilities and gains haste.";
    let program = verified("Creature — Goblin", text).program;
    assert_eq!(
        entries_and_moves(&program.operations),
        ["entry effect", "countered move"],
        "{text}: {program:?}"
    );
}

/// The trigger owns the payment, so the paid move is at the root of the
/// program. It commits before the instruction that reads the card it moved.
#[test]
fn an_instruction_follows_the_paid_return() {
    let ability = verified(
        "Artifact — Equipment",
        "Whenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}. If you do, return that card to the battlefield and attach this Equipment to it.",
    );
    assert!(
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.resolution_payment.is_some())
    );
    let operations = &ability.program.operations;
    assert_eq!(result_moves(operations), [5]);
    let (at, arrivals) = operations
        .windows(2)
        .enumerate()
        .find_map(|(at, pair)| match pair {
            [
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                },
                Operation::LoadCapture { out, .. },
            ] => Some((at, *out)),
            _ => None,
        })
        .expect("committed return");
    assert!(reads_register(&operations[at + 2..], arrivals));
}

/// The result-bearing move cannot exile a card with counters, so no
/// instruction follows such a move.
#[test]
fn an_instruction_after_a_move_without_a_result_is_refused() {
    let text =
        "When this creature dies, exile it with three time counters on it, then draw a card.";
    let found = refusals("Creature — Insect", text);
    assert!(
        found.contains(&NodeCapability::Engine(
            "instruction after an uncommitted move"
        )),
        "{found:?}"
    );
}

/// A library move is performed as the program reaches it, so the next
/// instruction follows it (rule 608.2c).
#[test]
fn an_instruction_follows_a_library_move() {
    for text in [
        "When this creature dies, put it on the bottom of its owner's library, then mill two cards.",
        "When this creature dies, shuffle it into its owner's library, then scry 2.",
    ] {
        let found = refusals("Creature — Insect", text);
        assert!(found.is_empty(), "{text}: {found:?}");
    }
}
