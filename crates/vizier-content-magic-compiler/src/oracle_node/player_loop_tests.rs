//! Loop bodies without a decision, and the near misses that stay refused.
use super::CompilePath;
use vizier_rules::{
    ActionKind, GATHERED_PLAYERS_CAPTURE, Operation, ProgramKind, ProposalKind, SelectorKind,
};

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

#[test]
fn every_hand_is_discarded_by_one_action() {
    let card = compile(
        "Creature",
        "When this creature dies, each player discards their hand.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    assert!(
        matches!(
            program.operations.as_slice(),
            [
                Operation::Select {
                    out,
                    selector: SelectorKind::PlayersInTurnOrder,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::DiscardHands,
                    inputs,
                    ..
                },
                Operation::Return,
            ] if inputs.as_slice() == [*out]
        ),
        "{program:?}"
    );
}

/// Rule 101.4: the hands of the opponents go as one event. The loop only
/// collects the players.
#[test]
fn the_hands_of_the_opponents_are_discarded_by_one_action() {
    let card = compile(
        "Creature",
        "When this creature enters, each opponent discards their hand.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    let gathered = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::LoadCapture {
                out,
                capture_tag: GATHERED_PLAYERS_CAPTURE,
            } = operation
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{program:?}"));
    assert!(
        matches!(
            program.operations.as_slice(),
            [.., Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                inputs,
                ..
            }, Operation::Return] if inputs.as_slice() == [gathered]
        ),
        "{program:?}"
    );
}

#[test]
fn an_ability_discards_every_hand_before_the_draws() {
    let card = compile(
        "Creature",
        "{1}{R}, {T}, Sacrifice this creature: Each player discards their hand, then draws seven cards.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    assert_eq!(program.kind, ProgramKind::Resolution);
    let discard = program.operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                ..
            }
        )
    });
    let draw = program.operations.iter().position(|operation| {
        matches!(operation, Operation::ForEach { operations, .. }
        if matches!(operations.as_slice(), [Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }]))
    });
    assert!(discard.is_some() && discard < draw, "{program:?}");
}

#[test]
fn every_hand_and_graveyard_moves_before_the_shuffles() {
    let card = compile(
        "Sorcery",
        "Each player shuffles their hand and graveyard into their library.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    let [
        Operation::Select { out: set, .. },
        Operation::ConstInt { .. },
        Operation::ApplyAction {
            kind: ActionKind::MoveHandsToLibraries,
            ..
        },
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    assert_eq!(collection, set);
    assert!(matches!(operations.as_slice(), [Operation::ApplyAction {
        kind: ActionKind::ShuffleLibrary, inputs, ..
    }] if inputs.as_slice() == [*item]));
}

/// Rule 603.10a: the cards of all players move in one event, so the batch
/// holds the whole loop and no batch is inside it.
#[test]
fn moves_of_all_players_form_one_batch() {
    fn batches(operations: &[Operation]) -> usize {
        operations
            .iter()
            .map(|operation| {
                if let Operation::Simultaneous { operations, .. } = operation {
                    1 + batches(operations)
                } else if let Operation::ForEach { operations, .. } = operation {
                    batches(operations)
                } else if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = operation
                {
                    batches(then_operations) + batches(else_operations)
                } else {
                    0
                }
            })
            .sum()
    }
    for (type_line, text) in [
        (
            "Artifact",
            "{2}{U}, {T}: Each opponent mills cards equal to the number of cards in their hand.",
        ),
        (
            "Artifact",
            "Imprint — When this artifact enters, each player exiles the top three cards of their library.",
        ),
    ] {
        let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities[0].program;
        assert_eq!(batches(&program.operations), 1, "{program:?}");
        assert!(
            matches!(
                program.operations.as_slice(),
                [.., Operation::Simultaneous { operations, .. }, Operation::Return]
                    if matches!(operations.as_slice(), [Operation::ForEach { .. }])
            ),
            "{program:?}"
        );
    }
}

#[test]
fn each_total_becomes_that_players_own_count() {
    let card = compile(
        "Sorcery",
        "Each player's life total becomes the number of creatures they control.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    let [
        ..,
        Operation::ForEach {
            operations, item, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    assert!(matches!(operations.last(), Some(Operation::ProposeEvent {
        kind: ProposalKind::LifeChange, inputs,
    }) if inputs.first() == Some(item)));
}

#[test]
fn loops_that_need_more_than_one_players_part_still_refuse() {
    for (type_line, text) in [
        // The draws follow the discard, and a decision can come between.
        (
            "Creature",
            "When this creature enters, each opponent discards their hand, then draws seven cards.",
        ),
        // A later instruction would not see the committed libraries.
        (
            "Artifact",
            "{2}{U}, {T}: Each opponent mills cards equal to the number of cards in their hand. Draw a card.",
        ),
    ] {
        assert!(compile(type_line, text).is_err(), "{text}");
    }
}
