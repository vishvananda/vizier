//! Operations whose operands their own node gives: counter recipients, damage
//! dealers, computed looks, stack copies, named choices and status changes.

use crate::gather::Gather as _;
use vizier_rules::{ActionKind, DecisionKind, Operation, ProposalKind};

use super::NodeAbility;
use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// The program of the first ability of an accepted spell or trigger.
fn program(type_line: &str, text: &str) -> vizier_rules::Program {
    assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    match audit(type_line, text)
        .into_iter()
        .find_map(|row| row.lowered)
    {
        Some(NodeAbility::Spell(body)) => body.program,
        Some(NodeAbility::Triggered(triggered)) => triggered.body.program,
        other => panic!("{text}: {other:?}"),
    }
}

fn count(operations: &[Operation], found: &impl Fn(&Operation) -> bool) -> usize {
    operations
        .iter()
        .map(|operation| {
            let inside = if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                count(operations, found)
            } else {
                0
            };
            inside + usize::from(found(operation))
        })
        .sum()
}

fn applies(program: &vizier_rules::Program, action: ActionKind) -> usize {
    count(
        &program.operations,
        &|operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == action),
    )
}

fn places(program: &vizier_rules::Program) -> usize {
    count(&program.operations, &|operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )
    })
}

fn refused_for(type_line: &str, text: &str, reason: &str) {
    let refused = refusals(type_line, text);
    assert!(
        refused.iter().any(|refusal| refusal.contains(reason)),
        "{text}: {refused:?}"
    );
}

#[test]
fn a_chosen_recipient_is_one_choice_and_one_batch() {
    for text in [
        "Put two +1/+1 counters on a creature you control.",
        "Put a loyalty counter on a planeswalker you control.",
        "Target opponent puts a deathtouch counter on a creature they control.",
    ] {
        let program = program("Sorcery", text);
        assert_eq!(applies(&program, ActionKind::ObjectSelection), 1, "{text}");
        assert_eq!(places(&program), 1, "{text}");
        assert!(
            program
                .operations
                .iter()
                .any(|operation| { matches!(operation, Operation::Simultaneous { .. }) }),
            "{text}"
        );
    }
}

#[test]
fn a_target_placement_makes_no_choice_at_resolution() {
    let program = program("Sorcery", "Put two +1/+1 counters on target creature.");
    assert_eq!(applies(&program, ActionKind::ObjectSelection), 0);
    assert_eq!(places(&program), 1);
}

/// The player answers yes or no, and after yes chooses the creature (rules
/// 608.2c and 608.2d).
#[test]
fn a_chosen_recipient_under_may_is_two_decisions() {
    let program = program(
        "Sorcery",
        "You may put two +1/+1 counters on a creature you control.",
    );
    assert!(
        vizier_rules::choice_prefix::staged_sequence(&program),
        "{program:?}"
    );
    assert_eq!(
        count(&program.operations, &|operation| matches!(
            operation,
            Operation::Choose {
                kind: DecisionKind::Boolean,
                ..
            }
        )),
        1
    );
    let offered = program.operations.iter().find_map(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            Some((then_operations, else_operations))
        } else {
            None
        }
    });
    let Some((accepted, declined)) = offered else {
        panic!("{program:?}");
    };
    assert!(declined.is_empty(), "{program:?}");
    assert_eq!(
        count(accepted, &|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            }
        )),
        1
    );
    assert_eq!(
        count(accepted, &|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                ..
            }
        )),
        1
    );
}

#[test]
fn every_kind_is_one_action_for_each_permanent() {
    for text in [
        "Double the number of each kind of counter on target permanent.",
        "Double the number of each kind of counter on any number of target permanents.",
        "Double the number of each kind of counter on each creature you control.",
    ] {
        let program = program("Instant", text);
        assert_eq!(
            applies(&program, ActionKind::DuplicateDepartedCounters),
            1,
            "{text}"
        );
        // An action cannot run inside a simultaneous block.
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| { matches!(operation, Operation::Simultaneous { .. }) }),
            "{text}"
        );
    }
}

#[test]
fn a_kind_that_a_player_must_choose_stays_refused() {
    refused_for(
        "Instant",
        "Choose a counter on target permanent. Put another counter of that kind on it.",
        "choosing which kind of counter to copy",
    );
    let text = "Remove up to five counters from target permanent.";
    let refused = refusals("Instant", text);
    assert!(refused.is_empty(), "{refused:?}");
}

/// The choice and the action name no permanent of the pack, so unrelated
/// permanents add no work to the program: it is the same for any board.
#[test]
fn the_programs_read_one_recipient_set() {
    let chosen = program("Sorcery", "Put a +1/+1 counter on a creature you control.");
    assert_eq!(
        count(&chosen.operations, &|operation| matches!(
            operation,
            Operation::Select { .. } | Operation::SelectMatching { .. }
        )),
        count(
            &program(
                "Sorcery",
                "Put a +1/+1 counter on each creature you control."
            )
            .operations,
            &|operation| matches!(
                operation,
                Operation::Select { .. } | Operation::SelectMatching { .. }
            )
        )
    );
}

#[test]
fn each_dealer_reads_its_own_power_in_one_event() {
    for text in [
        "Two target creatures you control each deal damage equal to their power to target creature an opponent controls.",
        "Creatures you control each deal damage equal to their power to target creature an opponent controls.",
    ] {
        let program = program("Sorcery", text);
        assert_eq!(
            applies(&program, ActionKind::ApplySourcePowerDamageToTarget),
            1,
            "{text}"
        );
    }
}

#[test]
fn damage_from_each_to_its_own_controller_stays_refused() {
    refused_for(
        "Instant",
        "Each creature deals 1 damage to its controller.",
        "damage from each source other than its power",
    );
}

#[test]
fn a_computed_look_is_skipped_at_zero() {
    for text in [
        "Scry X, where X is the number of creatures you control.",
        "Surveil X, where X is the number of artifacts you control.",
    ] {
        let program = program("Sorcery", text);
        assert!(
            program.operations.iter().any(|operation| matches!(
                operation,
                Operation::If { then_operations, .. }
                    if then_operations.iter().any(|inner| matches!(
                        inner,
                        Operation::ApplyAction { kind: ActionKind::ReorderRegionTop, .. }
                    ))
            )),
            "{text}"
        );
    }
}

#[test]
fn a_printed_look_has_no_test() {
    let program = program("Sorcery", "Scry 2.");
    assert_eq!(applies(&program, ActionKind::ReorderRegionTop), 1);
    assert!(
        !program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::If { .. }))
    );
}

#[test]
fn an_observed_copy_says_whether_it_may_take_new_targets() {
    for (text, retarget) in [
        (
            "Whenever you cast an instant or sorcery spell, copy it.",
            false,
        ),
        (
            "Whenever you cast an instant or sorcery spell, copy it. You may choose new targets for the copy.",
            true,
        ),
    ] {
        let program = program("Enchantment", text);
        assert_eq!(
            vizier_content_magic::casualty::is_copy_program(&program),
            retarget,
            "{text}"
        );
        assert_eq!(
            vizier_content_magic::casualty::is_same_targets_copy_program(&program),
            !retarget,
            "{text}"
        );
    }
}

#[test]
fn a_named_choice_of_actions_asks_one_branch_question() {
    let program = program(
        "Sorcery",
        "Target opponent faces a villainous choice — They lose 5 life, or they draw a card.",
    );
    assert_eq!(
        program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                Operation::Choose {
                    kind: vizier_rules::DecisionKind::Branch,
                    ..
                }
            ))
            .count(),
        1,
        "{:?}",
        program.operations
    );
}

#[test]
fn the_owner_chooses_between_two_library_places() {
    let program = program(
        "Sorcery",
        "The owner of target nonland permanent puts it into their library second from the top or on the bottom.",
    );
    let branches: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::If {
                then_operations, ..
            } = operation
            {
                Some(then_operations)
            } else {
                None
            }
        })
        .gather();
    assert_eq!(branches.len(), 2, "{:?}", program.operations);
    let deep = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PlaceTargetInLibraryFromTop,
                ..
            }
        )
    };
    assert_eq!(count(branches[0], &deep), 1);
}

#[test]
fn a_status_change_of_a_set_is_applied_to_each_member() {
    let program = program("Sorcery", "Transform all Humans.");
    assert_eq!(applies(&program, ActionKind::TransformObject), 1);
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::ForEach { .. }))
    );
}
