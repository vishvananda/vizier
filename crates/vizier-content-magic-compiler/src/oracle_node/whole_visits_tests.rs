//! Loops whose visits are whole, and choices of one player for each visit
//! that end in one action.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{
    ActionKind, GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE, Operation, Program,
    ProposalKind, QueryKind, Register, SelectorKind,
};

pub(super) fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    programs(type_line, text).map(|mut programs| programs.pop().expect("an ability"))
}

/// The program of each ability, with an ability before those that it creates.
pub(super) fn programs(type_line: &str, text: &str) -> Result<Vec<Program>, String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let programs = card
        .abilities
        .iter()
        .map(|ability| ability.program.clone())
        .collect();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(programs)
}

pub(super) fn refused(type_line: &str, text: &str, gap: &str) {
    let error = compile(type_line, text).expect_err(text);
    assert!(error.contains(gap), "{text}: {error}");
}

/// Every operation of the block, in order.
pub(super) fn all(operations: &[Operation]) -> Vec<&Operation> {
    operations
        .iter()
        .flat_map(|operation| {
            std::iter::once(operation).chain(
                vizier_rules::register_flow::blocks(operation)
                    .into_iter()
                    .flat_map(all),
            )
        })
        .collect()
}

pub(super) fn applies(operations: &[Operation], wanted: ActionKind) -> usize {
    all(operations)
        .into_iter()
        .filter(
            |operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted),
        )
        .count()
}

fn moves(operations: &[Operation]) -> usize {
    all(operations)
        .into_iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .count()
}

/// The loops of the root block.
pub(super) fn loops(program: &Program) -> Vec<(Register, &[Operation])> {
    program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ForEach {
                collection,
                operations,
                ..
            } = operation
            {
                Some((*collection, operations.as_slice()))
            } else {
                None
            }
        })
        .collect()
}

/// A stated first player is the order of the visits. Each visit moves its card
/// before the next one asks.
#[test]
fn a_stated_first_player_orders_whole_visits() {
    let program = compile(
        "Sorcery",
        "Starting with you, each player may put a permanent card from their hand onto the battlefield.",
    )
    .unwrap();
    let [(order, visit)] = loops(&program)[..] else {
        panic!("one loop: {program:?}");
    };
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Select { out, selector: SelectorKind::PlayersInTurnOrderFrom, inputs, .. }
            if *out == order && inputs[..] == [program.parameters[0]]
    )));
    assert_eq!(applies(visit, ActionKind::ObjectSelection), 1);
    assert_eq!(moves(visit), 1);
    assert_eq!(moves(&program.operations), 1);
}

/// The found cards part ways inside the visit, and the player shuffles there.
#[test]
fn a_search_whose_cards_part_ways_is_one_visit() {
    let program = compile(
        "Sorcery",
        "Each opponent may search their library for up to three basic land cards. They each put one \
         of those cards onto the battlefield tapped under your control and the rest onto the \
         battlefield tapped under their control. Then each player who searched their library this \
         way shuffles.",
    )
    .unwrap();
    let [(_, visit)] = loops(&program)[..] else {
        panic!("one loop: {program:?}");
    };
    assert_eq!(applies(visit, ActionKind::BindLibrarySelection), 1);
    assert_eq!(applies(visit, ActionKind::ObjectSelection), 1);
    assert_eq!(applies(visit, ActionKind::ShuffleLibrary), 1);
    assert_eq!(moves(visit), 2);
}

/// The controller picks for each player in turn order, and one action passes
/// control of all the picks to those players (rule 608.2e).
#[test]
fn picks_for_each_player_pass_control_at_once() {
    for (side, seats) in [("right", -1), ("left", 1)] {
        let program = compile(
            "Sorcery",
            &format!(
                "Each player gains control of a nonland permanent of your choice controlled by \
                 the player to their {side}."
            ),
        )
        .unwrap();
        let [(_, visit)] = loops(&program)[..] else {
            panic!("one loop: {program:?}");
        };
        let beside = visit.iter().find_map(|operation| {
            if let Operation::Query {
                kind: QueryKind::PlayerSeatedAfter,
                inputs,
                ..
            } = operation
            {
                inputs.last().copied()
            } else {
                None
            }
        });
        assert!(visit.iter().any(|operation| matches!(
            operation,
            Operation::ConstInt { out, value } if Some(*out) == beside && *value == seats
        )));
        assert_eq!(applies(visit, ActionKind::ObjectSelection), 1);
        assert_eq!(applies(visit, ActionKind::PassControl), 0);
        for gathered in [GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE] {
            assert!(all(visit).iter().any(|operation| matches!(
                operation,
                Operation::Capture { capture_tag, .. } if *capture_tag == gathered
            )));
        }
        let passes = program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction {
                    kind: ActionKind::PassControl,
                    inputs,
                    ..
                } = operation
                {
                    Some(inputs.as_slice())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        let [[objects, players]] = passes[..] else {
            panic!("one pass of control: {program:?}");
        };
        for (held, gathered) in [
            (objects, GATHERED_OBJECTS_CAPTURE),
            (players, GATHERED_PLAYERS_CAPTURE),
        ] {
            assert!(program.operations.iter().any(|operation| matches!(
                operation,
                Operation::LoadCapture { out, capture_tag } if out == held && *capture_tag == gathered
            )));
        }
    }
}

/// The offer is one loop, and a second loop gives each opponent who drew an
/// effect of their own.
#[test]
fn each_accepting_opponent_gets_an_effect_of_their_own() {
    let program = compile(
        "Sorcery",
        "Each player may draw a card. Each opponent who does can't attack you during their next turn.",
    )
    .unwrap();
    let effects =
        |operations: &[Operation]| applies(operations, ActionKind::CreateContinuousEffect);
    assert!(
        loops(&program)
            .last()
            .is_some_and(|(_, visit)| effects(visit) > 0),
        "{program:?}"
    );
    assert_eq!(
        effects(&program.operations),
        effects(loops(&program).last().unwrap().1)
    );
}

/// The visits and the neighbour of each of them take the same step from seat to
/// seat, which is the chosen direction. One action passes control of all
/// creatures after the last choice.
#[test]
fn a_chosen_direction_orders_the_visits_and_names_the_neighbour() {
    let program = compile(
        "Sorcery",
        "Choose left or right. Starting with you and proceeding in the chosen direction, each \
         player chooses a creature controlled by the next player in that direction. Each player \
         gains control of the creature they chose.",
    )
    .unwrap();
    let [(order, visit)] = loops(&program)[..] else {
        panic!("one loop: {program:?}");
    };
    let step = program.operations.iter().find_map(|operation| {
        if let Operation::Select {
            out,
            selector: SelectorKind::PlayersInTurnOrderFrom,
            inputs,
            ..
        } = operation
            && *out == order
        {
            inputs.get(1).copied()
        } else {
            None
        }
    });
    assert!(step.is_some(), "a directed order: {program:?}");
    let beside = visit.iter().find_map(|operation| {
        if let Operation::Query {
            kind: QueryKind::PlayerSeatedAfter,
            inputs,
            ..
        } = operation
        {
            inputs.last().copied()
        } else {
            None
        }
    });
    assert_eq!(beside, step);
    assert_eq!(applies(visit, ActionKind::ObjectSelection), 1);
    assert_eq!(applies(visit, ActionKind::PassControl), 0);
    assert_eq!(applies(&program.operations, ActionKind::PassControl), 1);
    // The same step orders the visits alone, and nothing else may read it.
    let visits = compile(
        "Sorcery",
        "Choose left or right. Starting with you and proceeding in the chosen direction, each \
         player chooses a creature controlled by the next player in that direction.",
    )
    .unwrap();
    assert_eq!(applies(&visits.operations, ActionKind::PassControl), 0);
    for unread in [
        "Choose left or right.",
        "Choose left or right. Draw a card.",
    ] {
        assert!(compile("Sorcery", unread).is_err(), "{unread}");
    }
}

/// The player who orders their own cards after other players did cannot see
/// those players' cards any more (rule 401.4). So the record of the pause
/// keeps only what the later visits read, and no total of the moved objects.
#[test]
fn a_question_about_the_own_cards_records_no_moved_object() {
    let program = compile(
        "Sorcery",
        "Each player shuffles all permanents they own into their library, then reveals that many \
         cards from the top of their library. Each player puts all artifact, creature, and land \
         cards revealed this way onto the battlefield, then does the same for enchantment cards, \
         then puts all cards revealed this way that weren't put onto the battlefield on the \
         bottom of their library.",
    )
    .unwrap();
    let waits = vizier_rules::choice_prefix::waiting_positions(&program).unwrap();
    let [wait] = waits.as_slice() else {
        panic!("one question: {waits:?}");
    };
    let staged = vizier_rules::choice_prefix::staged_choice(&program, wait).unwrap();
    let kept: Vec<u16> = staged
        .kept_captures
        .iter()
        .copied()
        .filter(|tag| vizier_rules::performed_total_capture(*tag))
        .collect();
    assert!(kept.is_empty(), "{kept:?}");
}
