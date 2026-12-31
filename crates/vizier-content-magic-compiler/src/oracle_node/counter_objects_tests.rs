//! Which objects or players hold the counters an instruction reads or changes.

use crate::gather::Gather as _;
use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};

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

fn contains(operations: &[Operation], found: &impl Fn(&Operation) -> bool) -> bool {
    operations.iter().any(|operation| {
        if found(operation) {
            return true;
        }
        if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
            operation
        {
            return contains(operations, found);
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return contains(then_operations, found) || contains(else_operations, found);
        }
        false
    })
}

fn reads_counters(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Query {
            kind: QueryKind::ObjectCounterCount,
            ..
        }
    )
}

fn changes_counters(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )
}

#[test]
fn doubling_reads_each_recipient_and_changes_its_counters() {
    for text in [
        "Double the number of +1/+1 counters on target creature.",
        "Double the number of +1/+1 counters on each creature you control.",
        "Choose any number of target creatures. Double the number of +1/+1 counters on each of them.",
    ] {
        let program = program("Instant", text);
        assert!(contains(&program.operations, &reads_counters), "{text}");
        assert!(contains(&program.operations, &changes_counters), "{text}");
    }
}

#[test]
fn doubling_a_group_is_one_batch() {
    let program = program(
        "Instant",
        "Double the number of +1/+1 counters on each creature you control.",
    );
    assert!(program.operations.iter().any(|operation| {
        matches!(operation, Operation::Simultaneous { operations, .. }
            if contains(operations, &reads_counters))
    }));
}

#[test]
fn doubling_after_a_placement_reads_after_it() {
    let program = program(
        "Instant",
        "Put a +1/+1 counter on target creature, then double the number of +1/+1 counters on that creature.",
    );
    assert!(vizier_rules::choice_prefix::reads_number_after_change(
        &program
    ));
}

#[test]
fn doubling_after_announced_distribution_reads_the_committed_counters() {
    let program = program(
        "Sorcery",
        "Distribute three +1/+1 counters among one, two, or three target creatures, then double the number of +1/+1 counters on each of those creatures.",
    );
    assert!(contains(&program.operations, &|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::DistributeCounters,
            ..
        }
    )));
    assert!(program.operations.iter().any(|operation| {
        matches!(operation, Operation::Simultaneous { operations, .. }
            if contains(operations, &reads_counters) && contains(operations, &changes_counters))
    }));
    assert!(vizier_rules::choice_prefix::reads_number_after_change(
        &program
    ));
}

#[test]
fn named_doubling_marks_a_read_after_an_earlier_counter_change() {
    use super::{bindings::Scope, context::Lowering};
    use oracle_ir_grammar::model::ir;

    let operation = ir::Operation::DoubleCounters {
        objects: ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        }),
        kind: Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1)),
    };
    let mut scope = Scope::default();
    scope.bindings.bind_target(
        0,
        0,
        vizier_rules::Register::new(0, vizier_rules::ValueType::Target),
        true,
    );
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    assert!(!scope.counts_after_change);
    super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation).unwrap();
    assert!(scope.counts_after_change);
}

#[test]
fn doubling_without_an_earlier_placement_needs_no_ordered_counter_read() {
    let program = program(
        "Instant",
        "Double the number of +1/+1 counters on target creature.",
    );
    assert!(!vizier_rules::choice_prefix::reads_number_after_change(
        &program
    ));
}

#[test]
fn doubling_the_counters_of_the_observed_creature_lowers() {
    let program = program(
        "Artifact — Equipment",
        "Whenever equipped creature attacks, double the number of +1/+1 counters on it.",
    );
    assert!(contains(&program.operations, &reads_counters));
}

#[test]
fn doubling_each_kind_copies_each_permanent_onto_itself() {
    for text in [
        "Double the number of each kind of counter on target creature.",
        "Double the number of each kind of counter on each creature you control.",
    ] {
        let program = program("Instant", text);
        assert!(
            contains(&program.operations, &|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DuplicateDepartedCounters,
                    ..
                }
            )),
            "{text}"
        );
    }
}

fn removes_every_kind(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RemoveAllCountersFromObject,
            ..
        }
    )
}

fn refused_for(type_line: &str, text: &str, reason: &str) {
    let refused = refusals(type_line, text);
    assert!(
        refused.iter().any(|refusal| refusal.contains(reason)),
        "{text}: {refused:?}"
    );
}

#[test]
fn a_stated_number_leaves_each_recipient() {
    for text in [
        "Remove a -1/-1 counter from target creature.",
        "Remove three loyalty counters from target planeswalker.",
        "Remove a -1/-1 counter from each creature you control.",
        "Remove two loyalty counters from each planeswalker.",
    ] {
        let program = program("Instant", text);
        assert!(contains(&program.operations, &changes_counters), "{text}");
        assert!(!contains(&program.operations, &reads_counters), "{text}");
    }
}

#[test]
fn a_group_loses_every_counter_of_one_kind_in_one_batch() {
    let program = program("Instant", "Remove all -1/-1 counters from each creature.");
    assert!(program.operations.iter().any(|operation| {
        matches!(operation, Operation::Simultaneous { operations, .. }
            if contains(operations, &reads_counters) && contains(operations, &changes_counters))
    }));
}

#[test]
fn every_counter_leaves_at_most_one_object() {
    for text in [
        "Remove all counters from target permanent.",
        "Remove all counters from up to one target creature.",
    ] {
        let program = program("Instant", text);
        assert!(contains(&program.operations, &removes_every_kind), "{text}");
    }
}

#[test]
fn every_counter_of_several_objects_is_removed_but_not_counted() {
    let lowered = program("Sorcery", "Remove all counters from all permanents.");
    assert!(contains(&lowered.operations, &|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::RemoveAllCountersFromObject,
            ..
        }
    )));
}

#[test]
fn counter_removals_that_need_more_are_refused() {
    refused_for(
        "Sorcery",
        "Choose one or more —\n• Destroy all creatures.\n• Destroy all planeswalkers.\n• Destroy all battles.\n• Exile all graveyards.\n• Each opponent loses all counters.",
        "removing all counters from a player",
    );
}

#[test]
fn named_removal_offers_a_count_bounded_by_the_target() {
    let program = program(
        "Instant",
        "Remove up to four charge counters from target noncreature artifact.",
    );
    let operations = &program.operations;
    assert!(contains(operations, &reads_counters));
    assert!(contains(operations, &|operation| matches!(
        operation,
        Operation::Select {
            selector: vizier_rules::SelectorKind::NumberRangeOptions,
            ..
        }
    )));
    assert!(contains(operations, &changes_counters));
    assert!(!contains(operations, &|operation| matches!(
        operation,
        Operation::Choose {
            kind: vizier_rules::DecisionKind::CounterKind,
            ..
        }
    )));
}

#[test]
fn a_player_holds_the_counted_counters() {
    for text in [
        "Draw a card for each experience counter you have.",
        "Target player discards a card for each poison counter they have.",
    ] {
        let program = program("Sorcery", text);
        assert!(contains(&program.operations, &reads_counters), "{text}");
    }
}

#[test]
fn a_counter_total_over_several_players_is_one_read() {
    let program = program(
        "Sorcery",
        "Create a 1/1 green Snake creature token with deathtouch for each poison counter your opponents have.",
    );
    assert!(contains(&program.operations, &|operation| {
        matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::PlayerCounterExtreme,
                ..
            }
        )
    }));
}

#[test]
fn a_static_count_of_your_counters_is_read_continuously() {
    for text in [
        "This creature gets +1/+1 for each experience counter you have.",
        "Creatures you control get +1/+0 for each experience counter you have.",
    ] {
        assert_eq!(
            refusals("Creature — Human", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
}

/// Rule 608.2d: the player chooses each counter as the spell resolves.
#[test]
fn a_bounded_choice_of_counters_is_asked_for() {
    let text = "Remove up to three counters from target permanent.";
    let refused = refusals("Instant", text);
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn one_more_of_each_kind_reaches_a_target_permanent_or_player() {
    let text = "{T}: For each kind of counter on target permanent or player, \
                give that permanent or player another counter of that kind.";
    assert_eq!(refusals("Creature", text), Vec::<String>::new());
    let rows = format!("{:?}", audit("Creature", text));
    assert!(rows.contains("AnyPermanentOrPlayer"), "{rows}");
    assert!(rows.contains("GiveAnotherOfEachCounter"), "{rows}");
}

#[test]
fn distributed_targets_supply_their_own_counter_reads_and_doubling_proposals() {
    use vizier_rules::SelectorKind;

    let program = program(
        "Sorcery",
        "Distribute three +1/+1 counters among one, two, or three target creatures, then double the number of +1/+1 counters on each of those creatures.",
    );
    let (distribution_at, targets) = program
        .operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::ApplyAction {
                kind: ActionKind::DistributeCounters,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            Some((index, *inputs.first()?))
        })
        .expect("announced distribution");
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Select { out, selector: SelectorKind::LegalTargetsInGroup, .. }
            if *out == targets
    )));
    let objects = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsFromTargets,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            (inputs.as_slice() == [targets]).then_some(*out)
        })
        .expect("objects from the same legal targets");
    let (batch_at, body, item) = program
        .operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::Simultaneous { operations, .. } = op else {
                return None;
            };
            operations.iter().find_map(|op| {
                let Operation::ForEach {
                    collection,
                    item,
                    operations,
                    ..
                } = op
                else {
                    return None;
                };
                (*collection == objects).then_some((index, operations, *item))
            })
        })
        .expect("simultaneous iteration over the same targets");
    assert!(distribution_at < batch_at);
    let target = body
        .iter()
        .find_map(|op| {
            let Operation::AsTarget { out, input } = op else {
                return None;
            };
            (*input == item).then_some(*out)
        })
        .expect("each object is its own target");
    let (read_at, count, counter) = body
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::Query {
                out,
                kind: QueryKind::ObjectCounterCount,
                inputs,
            } = op
            else {
                return None;
            };
            if inputs.first() == Some(&target) && inputs.len() == 2 {
                Some((index, *out, inputs[1]))
            } else {
                None
            }
        })
        .expect("current count of each target");
    let proposal_at = body
        .iter()
        .position(|op| {
            matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                    if inputs.as_slice() == [target, counter, count]
            )
        })
        .expect("that count is put on the same target");
    assert!(read_at < proposal_at);
}
