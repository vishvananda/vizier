//! Graveyard shuffles of every player and whole-hand loops among other
//! instructions.
use super::CompilePath;
use crate::gather::Gather as _;
use vizier_rules::{ActionKind, Operation, Program, ProposalKind};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn nested(operation: &Operation) -> Vec<&Operation> {
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        operations.iter().collect()
    } else if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        then_operations.iter().chain(else_operations).gather()
    } else {
        Vec::new()
    }
}

fn holds(operation: &Operation, wanted: fn(&Operation) -> bool) -> bool {
    wanted(operation)
        || nested(operation)
            .into_iter()
            .any(|inner| holds(inner, wanted))
}

fn shuffle(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        }
    )
}

fn zone_move(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )
}

fn draw(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )
}

fn hands(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::MoveHandsToLibraries,
            ..
        }
    )
}

fn first(program: &Program, wanted: fn(&Operation) -> bool) -> Option<usize> {
    program
        .operations
        .iter()
        .position(|operation| holds(operation, wanted))
}

/// Rules 603.10a and 608.2e: the cards of all players move in one batch, and
/// no shuffle is inside it.
#[test]
fn every_graveyard_moves_before_the_first_shuffle() {
    for text in [
        "Each player shuffles their graveyard into their library.",
        "Each opponent shuffles their graveyard into their library.",
    ] {
        let card = compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities[0].program;
        let batches: Vec<_> = program
            .operations
            .iter()
            .filter(|operation| matches!(operation, Operation::Simultaneous { .. }))
            .collect();
        assert_eq!(batches.len(), 1, "{program:?}");
        assert!(holds(batches[0], zone_move), "{program:?}");
        assert!(!holds(batches[0], shuffle), "{program:?}");
        assert!(
            first(program, zone_move) < first(program, shuffle),
            "{program:?}"
        );
    }
}

/// Rule 608.2c: the hands move before the draws of a later instruction, also
/// when more instructions follow.
#[test]
fn a_whole_hand_loop_keeps_its_place_in_a_sequence() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Each player shuffles their hand and graveyard into their library, then draws seven cards. You gain 3 life.",
        ),
        (
            "Artifact",
            "{2}, {T}: Each player shuffles their hand and graveyard into their library. You draw seven cards.",
        ),
        (
            "Creature",
            "{5}{U}{U}: Each player shuffles their hand and graveyard into their library, then draws seven cards. Put a +1/+1 counter on this creature.",
        ),
    ] {
        let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities[0].program;
        let moved = first(program, hands);
        assert!(moved.is_some(), "{program:?}");
        assert!(moved < first(program, shuffle), "{program:?}");
        assert!(
            first(program, shuffle) < first(program, draw),
            "{program:?}"
        );
    }
}

#[test]
fn a_mode_may_move_every_hand() {
    let text = "Choose one —\n• Each player shuffles their hand and graveyard into their library.\n• Each player draws seven cards.\nEntwine {2}";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn near_misses_of_the_two_readings_still_refuse() {
    for text in [
        // Only a whole graveyard waits for the shuffle.
        "Each player shuffles all creature cards from their graveyard into their library.",
        // A later player's number would read what an earlier player did.
        "Each player may discard their hand and draw cards equal to the number of cards in their graveyard.",
    ] {
        assert!(compile("Sorcery", text).is_err(), "{text}");
    }
}

/// The batch is one instruction, so a later one follows the last shuffle
/// (rule 608.2c).
#[test]
fn an_instruction_after_the_graveyard_batch_follows_the_shuffles() {
    let text = "Each player shuffles their graveyard into their library. Draw a card.";
    let card = compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
    let program = &card.abilities[0].program;
    let batches: Vec<_> = program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::Simultaneous { .. }))
        .collect();
    assert_eq!(batches.len(), 1, "{program:?}");
    assert!(holds(batches[0], zone_move), "{program:?}");
    assert!(!holds(batches[0], shuffle), "{program:?}");
    assert!(
        first(program, zone_move) < first(program, shuffle),
        "{program:?}"
    );
    assert!(
        first(program, shuffle) < first(program, draw),
        "{program:?}"
    );
}
