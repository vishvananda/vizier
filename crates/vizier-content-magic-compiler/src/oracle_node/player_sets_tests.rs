//! Player sets beside other instructions.
use super::CompilePath;
use super::tests::probe_source;
use crate::gather::Gather as _;
use vizier_rules::choice_prefix::staged_sequence;
use vizier_rules::{
    ActionKind, ChoosingPlayers, IntegerComparison, Operation, Program, ProposalKind, Register,
};

fn program(text: &str) -> Program {
    let source = probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let programs = card
        .abilities
        .iter()
        .map(|ability| ability.program.clone())
        .collect::<Vec<_>>();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let [program] = programs.as_slice() else {
        panic!("{text}: {programs:?}");
    };
    program.clone()
}

fn constant(program: &Program, register: Register) -> Option<i64> {
    program.operations.iter().find_map(|operation| {
        if let Operation::ConstInt { out, value } = operation
            && *out == register
        {
            Some(*value)
        } else {
            None
        }
    })
}

/// Every operation of a list, with those of its blocks.
fn flattened(operations: &[Operation]) -> Vec<&Operation> {
    let mut found = Vec::new();
    for operation in operations {
        found.push(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            found.extend(flattened(block));
        }
    }
    found
}

/// The total of the one counting loop. A member adds to it only when its
/// comparison of the given kind holds.
fn counted_total(program: &Program, wanted: IntegerComparison) -> Register {
    let loops = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach { operations, .. } = operation {
                Some(flattened(operations))
            } else {
                None
            }
        })
        .gather::<Vec<_>>();
    let [body] = loops.as_slice() else {
        panic!("{program:?}");
    };
    let holds = body
        .iter()
        .find_map(|operation| {
            if let Operation::CompareInt {
                out, comparison, ..
            } = operation
                && *comparison == wanted
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("{program:?}"));
    let added = body.iter().find_map(|operation| {
        if let Operation::If {
            condition,
            then_operations,
            ..
        } = operation
            && *condition == holds
        {
            flattened(then_operations).into_iter().find_map(|inner| {
                if let Operation::CheckedAdd { out, left, .. } = inner
                    && out == left
                {
                    Some(*out)
                } else {
                    None
                }
            })
        } else {
            None
        }
    });
    added.unwrap_or_else(|| panic!("{program:?}"))
}

/// The choosers, the bounds and the hand flag of each joint choice.
fn choices(program: &Program) -> Vec<[Option<i64>; 4]> {
    program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction {
                kind: ActionKind::PlayersObjectSelection,
                inputs,
                ..
            } = operation
            {
                Some([1, 3, 4, 5].map(|index| constant(program, inputs[index])))
            } else {
                None
            }
        })
        .collect()
}

fn discards_each_chosen_card(program: &Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ForEach { operations, .. }
                if matches!(
                    operations.as_slice(),
                    [Operation::ProposeEvent {
                        kind: ProposalKind::Discard,
                        ..
                    }]
                )
        )
    })
}

/// Rule 101.4: the players choose in turn order and then all discard at the
/// same time, also when the discard is one instruction of several.
#[test]
fn a_group_discard_beside_other_instructions_is_one_joint_choice() {
    for (text, choosers, count) in [
        (
            "Each opponent discards a card and you draw a card.",
            ChoosingPlayers::Opponents,
            1,
        ),
        (
            "You draw a card. Each opponent discards two cards.",
            ChoosingPlayers::Opponents,
            2,
        ),
        (
            "Each opponent discards a card and loses 2 life.",
            ChoosingPlayers::Opponents,
            1,
        ),
        (
            "Each player discards a card. You gain 2 life.",
            ChoosingPlayers::All,
            1,
        ),
    ] {
        let program = program(text);
        assert_eq!(
            choices(&program),
            [[Some(choosers.operand()), Some(count), Some(count), Some(1)]],
            "{text}: {program:?}"
        );
        assert!(discards_each_chosen_card(&program), "{text}: {program:?}");
        assert!(staged_sequence(&program), "{text}: {program:?}");
    }
}

/// Rule 701.9b: a random discard is not a choice. Each opponent discards in
/// the loop, and the later draw follows all of them (rule 608.2c).
#[test]
fn a_random_discard_of_each_opponent_precedes_a_later_draw() {
    let program = program("Each opponent discards a card at random. You draw a card.");
    let discards = program.operations.iter().position(|operation| {
        matches!(operation, Operation::ForEach { operations, .. }
        if flattened(operations).iter().any(|inner| matches!(
            inner,
            Operation::ApplyAction { kind: ActionKind::DiscardRandom, .. }
        )))
    });
    let draws = program.operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            }
        )
    });
    let (Some(discards), Some(draws)) = (discards, draws) else {
        panic!("{program:?}");
    };
    assert!(discards < draws, "{program:?}");
}

/// A resolution can ask the players again after their first choice has taken
/// effect (rule 608.2c).
#[test]
fn a_second_joint_choice_follows_the_first() {
    for text in [
        "Each opponent sacrifices a creature or planeswalker of their choice, then discards a card.",
        "Each opponent sacrifices a nontoken enchantment of their choice, then sacrifices a \
         nontoken creature of their choice.",
        "Each player chooses a number of lands they control equal to the number of lands \
         controlled by the player who controls the fewest, then sacrifices the rest. Players \
         sacrifice creatures and discard cards the same way.",
    ] {
        program(text);
    }
}

/// Whether the loop over the players compares a number and branches before it
/// acts.
fn tests_each_player(program: &Program) -> bool {
    fn guards(operations: &[Operation]) -> bool {
        operations
            .iter()
            .any(|inner| matches!(inner, Operation::CompareInt { .. }))
            && operations
                .iter()
                .any(|inner| matches!(inner, Operation::If { .. }))
            || operations.iter().any(|inner| {
                matches!(inner, Operation::If { then_operations, .. } if guards(then_operations))
            })
    }
    program.operations.iter().any(
        |operation| matches!(operation, Operation::ForEach { operations, .. } if guards(operations)),
    )
}

/// Rule 608.2c: each player who passes the printed test acts.
#[test]
fn a_player_test_is_one_guard_in_the_loop_over_the_players() {
    for text in [
        "Each player who controls a creature with power 4 or greater draws a card. Then destroy all creatures.",
        "Each opponent who doesn't control an Elf loses 1 life.",
        "Each opponent with no cards in hand loses 10 life.",
        "Each opponent who has three or more poison counters loses 3 life.",
    ] {
        let program = program(text);
        assert!(tests_each_player(&program), "{text}: {program:?}");
    }
}

/// Rule 608.2h: a computed threshold is read once, so an effect on an
/// earlier player cannot move it.
#[test]
fn a_computed_player_threshold_is_read_before_the_loop() {
    let program = program(
        "Each player with fewer cards in hand than the player with the most cards in hand draws cards equal to the difference.",
    );
    assert!(tests_each_player(&program), "{program:?}");
    let before = program
        .operations
        .iter()
        .position(|operation| matches!(operation, Operation::ForEach { .. }))
        .unwrap_or_else(|| panic!("{program:?}"));
    let thresholds = program.operations[..before]
        .iter()
        .filter_map(|operation| {
            if let Operation::Query { out, .. } = operation {
                Some(*out)
            } else {
                None
            }
        })
        .gather::<Vec<_>>();
    assert!(
        flattened(&program.operations[before..])
            .iter()
            .any(|operation| matches!(operation,
            Operation::CompareInt { right, comparison: IntegerComparison::LessThan, .. }
                if thresholds.contains(right))),
        "{program:?}"
    );
}

/// A program adds up the players who pass a test in one loop.
#[test]
fn a_draw_for_each_player_who_passes_a_test_reads_the_total() {
    let program = program("Draw a card for each opponent who controls fewer creatures than you.");
    let total = counted_total(&program, IntegerComparison::LessThan);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
            Operation::ProposeEvent { kind: ProposalKind::Draw, inputs }
                if inputs.contains(&total))),
        "{program:?}"
    );
}

fn compiles(type_line: &str, text: &str) -> crate::CompiledCard {
    let mut source = probe_source(type_line, text);
    if type_line.contains("Creature") {
        source.power = Some("1".into());
        source.toughness = Some("1".into());
    }
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// Rules 603.4 and 608.2h: whether any player or every player passes, and
/// whether one named player is in the other set.
#[test]
fn a_test_for_one_player_of_a_set_needs_no_count() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Return target nonland permanent to its owner's hand. If you controlled that permanent, draw a card.",
        ),
        (
            "Creature",
            "When this creature enters, if there is no monarch, you become the monarch.",
        ),
        (
            "Creature",
            "At the beginning of your upkeep, if your opponents control no creatures, this creature deals 4 damage to you.",
        ),
        (
            "Artifact",
            "At the beginning of your upkeep, if each player has 10 or less life, sacrifice this artifact.",
        ),
    ] {
        compiles(type_line, text);
    }
}

#[test]
fn a_count_of_players_who_pass_a_test_is_one_loop() {
    let program = program(
        "Create X 1/1 white Spirit creature tokens with flying, where X is the number of opponents who control more lands than you.",
    );
    let total = counted_total(&program, IntegerComparison::GreaterThan);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation,
            Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs }
                if inputs.contains(&total))),
        "{program:?}"
    );
}

/// A group discard after another instruction is one joint choice (rules
/// 101.4 and 608.2c).
#[test]
fn a_group_discard_follows_another_instruction() {
    compiles(
        "Creature — Goblin",
        "At the beginning of combat on your turn, you may discard a card. If you do, each \
         opponent discards a card.",
    );
}
