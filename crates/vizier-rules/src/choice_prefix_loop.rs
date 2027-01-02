//! A wait inside a loop over players or objects. The loop visits them in order,
//! so the record of a pause needs only the visit that waits and what the
//! finished visits left for later instructions. Registers of the body do not
//! leave it, so what a finished visit leaves is in the state or in a capture.
//! One level of loop has a position.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use super::{
    ChoiceBranch, ChoicePosition, arrival_captures, holds, read_only, restarts, within,
    written_captures,
};
use crate::register_flow::blocks;
use crate::{
    ActionKind, CaptureSpec, DIE_RESULT_CAPTURE, DISCARDED_CARDS_CAPTURE, DISCARDED_COUNT_CAPTURE,
    GATHERED_AMOUNT_CAPTURE, GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE,
    GATHERED_PLAYERS_CAPTURE, GATHERED_STEP_CAPTURE, GATHERED_STEP_CAPTURES, Operation, Register,
    SACRIFICED_OBJECTS_CAPTURE, TALLIED_PLAYERS_CAPTURE, ValueType,
};

/// The loop that holds a position.
pub(super) struct Each<'a> {
    /// The place of the finished visits among the completed operations.
    pub order: usize,
    /// The register of the player or object of one visit. The loop frame
    /// gives it.
    pub item: Register,
    /// The loop itself. It runs again for the later players.
    pub operation: &'a Operation,
    /// The first of the remaining operations that follows the loop.
    pub after: usize,
}

/// The block of a loop over players or objects.
pub(super) fn body(operation: &Operation) -> Option<(Register, &[Operation])> {
    let Operation::ForEach {
        item, operations, ..
    } = operation
    else {
        return None;
    };
    matches!(item.value_type, ValueType::Player | ValueType::Object)
        .then_some((*item, operations.as_slice()))
}

/// The block that a loop over players or objects runs for each of them.
#[must_use]
pub fn loop_body(operation: &Operation) -> Option<&[Operation]> {
    body(operation).map(|(_, block)| block)
}

impl ChoicePosition {
    /// Whether a loop holds the position.
    #[must_use]
    pub fn in_loop(&self) -> bool {
        self.branches
            .iter()
            .any(|(_, branch)| *branch == ChoiceBranch::Each)
    }

    /// Whether a condition outside every loop holds the position.
    #[must_use]
    pub(super) fn conditional(&self) -> bool {
        self.branches
            .first()
            .is_some_and(|(_, branch)| *branch != ChoiceBranch::Each)
    }
}

/// Whether an instruction of the loop can put values into the captures that
/// the loop gathers over all its visits.
#[must_use]
pub const fn gathered_capture(tag: u16) -> bool {
    matches!(
        tag,
        GATHERED_PLAYERS_CAPTURE
            | crate::GATHERED_CREATURE_TYPES_CAPTURE
            | crate::GATHERED_COLORS_CAPTURE
            | GATHERED_OBJECTS_CAPTURE
            | GATHERED_DISCARDS_CAPTURE
            | GATHERED_AMOUNT_CAPTURE
            | TALLIED_PLAYERS_CAPTURE
    ) || tag >= GATHERED_STEP_CAPTURE && tag < GATHERED_STEP_CAPTURE + GATHERED_STEP_CAPTURES
}

/// The most effects that one visit of a loop in the root block has.
pub(super) fn visit_effects(operations: &[Operation]) -> usize {
    operations
        .iter()
        .filter_map(body)
        .map(|(_, block)| block_effects(block))
        .max()
        .unwrap_or(0)
}

fn block_effects(operations: &[Operation]) -> usize {
    operations
        .iter()
        .map(|operation| {
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return block_effects(then_operations).max(block_effects(else_operations));
            }
            usize::from(
                !read_only(operation)
                    && !matches!(
                        operation,
                        Operation::Return
                            | Operation::ApplyAction {
                                kind: ActionKind::InspectLibraryTop,
                                ..
                            }
                    ),
            )
        })
        .sum()
}

/// The tags that the operations write and that a later visit overwrites.
/// Gathered captures and the discard and die records have their own rules.
pub(super) fn written(operations: &[Operation], tags: &mut BTreeSet<u16>) {
    for operation in operations {
        if let Operation::Capture { capture_tag, .. } = operation
            && !gathered_capture(*capture_tag)
        {
            tags.insert(*capture_tag);
        }
        tags.extend(
            written_captures(operation)
                .iter()
                .map(|capture| capture.tag)
                .filter(|tag| {
                    ![
                        DISCARDED_CARDS_CAPTURE,
                        DISCARDED_COUNT_CAPTURE,
                        DIE_RESULT_CAPTURE,
                    ]
                    .contains(tag)
                }),
        );
        for block in blocks(operation) {
            written(block, tags);
        }
    }
}

/// The captures that every visit of the loop, or every pass of a repeated
/// process, writes for itself.
#[must_use]
pub fn visit_captures(program: &crate::Program, position: &ChoicePosition) -> BTreeSet<u16> {
    let mut tags = BTreeSet::new();
    if !position.in_loop() {
        pass_arrivals(program, position, &mut tags);
        return tags;
    }
    let mut operations = program.operations.as_slice();
    for (index, branch) in &position.branches {
        let Some(operation) = operations.get(*index) else {
            break;
        };
        if let Some((_, block)) = body(operation)
            && *branch == ChoiceBranch::Each
        {
            written(block, &mut tags);
            break;
        }
        let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        else {
            break;
        };
        operations = if *branch == ChoiceBranch::Then {
            then_operations
        } else {
            else_operations
        };
    }
    tags
}

/// What the actions and the moves that a pass of a repeated process makes from
/// the choice on capture. A pause holds those of the pass before. One is dead
/// only if neither the rest of this pass nor the start of the next reads it
/// before the pass writes it again (rule 608.2c). The work is linear in the
/// program for each such capture.
fn pass_arrivals(program: &crate::Program, position: &ChoicePosition, tags: &mut BTreeSet<u16>) {
    let repeats = program
        .operations
        .iter()
        .any(|operation| within(operation, &restarts));
    if !position.branches.is_empty() || !repeats {
        return;
    }
    let rest = program.operations.get(position.at..).unwrap_or_default();
    // A process goes back to the instruction after its mark, or to the start.
    let start = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ProcessStart,
                    ..
                }
            )
        })
        .map_or(0, |mark| mark + 1);
    let next = program.operations.get(start..).unwrap_or_default();
    let mut writes = Vec::new();
    for operation in rest {
        arrival_captures(operation, &program.captures, &mut writes);
        writes.extend(
            written_captures(operation)
                .iter()
                .map(|capture| capture.tag),
        );
        if sacrifices_batch(operation) {
            writes.push(SACRIFICED_OBJECTS_CAPTURE);
        }
    }
    tags.extend(writes.into_iter().filter(|tag| {
        !read_before_write(rest, *tag, &program.captures)
            && !read_before_write(next, *tag, &program.captures)
    }));
}

/// A batch of sacrifices also records what it took.
pub(super) const fn sacrifices_batch(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            ..
        }
    )
}

/// Whether an operation reads the capture before one of them writes it. A
/// write in a block counts only inside that block.
fn read_before_write(operations: &[Operation], tag: u16, declared: &[CaptureSpec]) -> bool {
    for operation in operations {
        let inner = blocks(operation);
        if matches!(operation, Operation::LoadCapture { capture_tag, .. } if *capture_tag == tag)
            || inner
                .iter()
                .any(|block| read_before_write(block, tag, declared))
        {
            return true;
        }
        let mut arrivals = Vec::new();
        if inner.is_empty() {
            arrival_captures(operation, declared, &mut arrivals);
        }
        if arrivals.contains(&tag)
            || tag == SACRIFICED_OBJECTS_CAPTURE && sacrifices_batch(operation)
            || matches!(operation, Operation::Capture { capture_tag, .. } if *capture_tag == tag)
            || written_captures(operation)
                .iter()
                .any(|capture| capture.tag == tag)
        {
            return false;
        }
    }
    false
}

/// The captures that completed instructions wrote and that a later one loads
/// before the program writes them again: the totals of a vote with two
/// results, or what the resolution did (rule 608.2c). The rebuild skips the
/// completed instructions, so the record of the pause has to hold the values.
/// A later effect that takes every captured value (`retained`) also takes each
/// total, and `completed_captures` has the rule of the others. The work is
/// linear in the instructions for each such capture.
pub(super) fn loaded_later(
    program: &crate::Program,
    before: &[(usize, usize, &Operation)],
    remaining: &[Operation],
    retained: bool,
) -> BTreeSet<u16> {
    if retained {
        return totals(program).collect();
    }
    let mut tags = completed_results(program, before);
    tags.retain(|tag| read_before_write(remaining, *tag, &program.captures));
    tags
}

/// The running totals of the program. Each completed instruction can add to
/// one.
fn totals(program: &crate::Program) -> impl Iterator<Item = u16> {
    program
        .captures
        .iter()
        .map(|capture| capture.tag)
        .filter(|tag| crate::performed_total_capture(*tag))
}

/// The captures that the completed instructions can have written. Gathered
/// captures and the discard and die records have their own rules.
fn completed_results(
    program: &crate::Program,
    before: &[(usize, usize, &Operation)],
) -> BTreeSet<u16> {
    let mut tags = totals(program).collect::<BTreeSet<_>>();
    let mut arrivals = Vec::new();
    for (_, _, operation) in before {
        written(std::slice::from_ref(*operation), &mut tags);
        arrival_captures(operation, &program.captures, &mut arrivals);
        if within(operation, &sacrifices_batch) {
            tags.insert(SACRIFICED_OBJECTS_CAPTURE);
        }
    }
    tags.extend(arrivals);
    tags
}

/// The results that the loads before the pause read again: a total, the
/// sacrificed permanents or the discarded cards. A result that is read after
/// the last change stays in its capture, and the register that holds it is
/// not in the record (rule 608.2c). The rebuild repeats the load but not the
/// instruction that wrote the capture, so the record of the pause has to hold
/// the value. `replay` has the instructions of each level that run again. The
/// work is linear in the instructions for each such capture.
pub(super) fn loaded_again(
    program: &crate::Program,
    before: &[(usize, usize, &Operation)],
    replay: &[BTreeSet<usize>],
) -> BTreeSet<u16> {
    let mut tags = completed_results(program, before);
    tags.extend([DISCARDED_CARDS_CAPTURE, DISCARDED_COUNT_CAPTURE]);
    tags.retain(|tag| {
        let loads = |operation: &Operation| matches!(operation, Operation::LoadCapture { capture_tag, .. } if capture_tag == tag);
        before.iter().any(|(level, index, operation)| {
            replay
                .get(*level)
                .is_some_and(|block| block.contains(index))
                && within(operation, &loads)
        })
    });
    tags
}

/// Whether no instruction after the loop reads a capture that the visits
/// write. The record of a pause does not hold such a value of a finished
/// visit. An instruction that writes the capture again, such as the selection
/// of a later loop, reads its own value.
pub(super) fn captures_stay_inside(each: &Each<'_>, remaining: &[Operation]) -> bool {
    let mut tags = BTreeSet::new();
    for block in blocks(each.operation) {
        written(block, &mut tags);
    }
    !reads_from_visit(remaining.get(each.after..).unwrap_or_default(), tags)
}

/// Whether an operation reads a capture of `tags` before the program writes
/// that capture again, as a later choice does with its answer. A write in a
/// block counts only inside that block.
fn reads_from_visit(operations: &[Operation], mut tags: BTreeSet<u16>) -> bool {
    for operation in operations {
        if matches!(operation, Operation::LoadCapture { capture_tag, .. } if tags.contains(capture_tag))
            || blocks(operation)
                .into_iter()
                .any(|block| reads_from_visit(block, tags.clone()))
        {
            return true;
        }
        if let Operation::Capture { capture_tag, .. } = operation {
            tags.remove(capture_tag);
        }
        for capture in written_captures(operation) {
            tags.remove(&capture.tag);
        }
    }
    false
}

/// Whether the program writes each of its captures before it reads it, so no
/// one else has a value to give for it. A die result is such a value by its
/// own rule. The work is linear in the program and its captures.
#[must_use]
pub fn writes_its_captures(program: &crate::Program) -> bool {
    let tags = program
        .captures
        .iter()
        .map(|capture| capture.tag)
        .filter(|tag| *tag != DIE_RESULT_CAPTURE)
        .collect();
    !reads_from_visit(&program.operations, tags)
}

/// The gathered captures that the record of a pause holds: the completed
/// operations wrote them, and a later instruction reads or extends them, or a
/// later effect takes every captured value (`retained`).
pub(super) fn gathered_records(
    before: &[(usize, usize, &Operation)],
    remaining: &[Operation],
    retained: bool,
) -> impl Iterator<Item = u16> {
    [
        GATHERED_PLAYERS_CAPTURE,
        crate::GATHERED_CREATURE_TYPES_CAPTURE,
        crate::GATHERED_COLORS_CAPTURE,
        GATHERED_OBJECTS_CAPTURE,
        GATHERED_DISCARDS_CAPTURE,
        GATHERED_AMOUNT_CAPTURE,
        TALLIED_PLAYERS_CAPTURE,
    ]
    .into_iter()
    .chain(GATHERED_STEP_CAPTURE..GATHERED_STEP_CAPTURE + GATHERED_STEP_CAPTURES)
    .filter(move |wanted| {
        let writes = |operation: &Operation| {
            matches!(operation, Operation::Capture { capture_tag, .. } if capture_tag == wanted)
                // The settlement of the payment writes the amount.
                || *wanted == GATHERED_AMOUNT_CAPTURE
                    && matches!(operation, Operation::PayCost { cost, .. } if cost.any || cost.repeated)
        };
        let uses = |operation: &Operation| {
            writes(operation)
                || matches!(operation, Operation::LoadCapture { capture_tag, .. } if capture_tag == wanted)
        };
        (before
            .iter()
            .any(|(_, _, operation)| writes(operation) || holds(operation, &writes))
            // An earlier pass of a repeated process added to the amounts.
            || *wanted == TALLIED_PLAYERS_CAPTURE
                && remaining.iter().any(|operation| within(operation, &writes)))
            && (retained
                // Rebuild later choices from these public answers. A LoadCapture
                // before the wait may have used them to compute the domain.
                || matches!(*wanted,
                    crate::GATHERED_CREATURE_TYPES_CAPTURE | crate::GATHERED_COLORS_CAPTURE)
                || remaining.iter().any(|operation| within(operation, &uses)))
    })
}

/// A visit gathers exactly one public answer for its own player. The
/// collection and option registers must be bound by the enclosing program.
pub(super) fn public_visit<Q, A, C>(
    operation: &crate::OperationIr<Q, A, C>,
) -> Option<(Register, Register, u16)> {
    use crate::{DecisionKind, OperationIr};
    let OperationIr::ForEach {
        collection,
        item,
        operations,
        authority: crate::IterationAuthority::FiniteCollection,
        maximum: crate::MAXIMUM_BOUNDED_ITEMS,
    } = operation
    else {
        return None;
    };
    let [
        OperationIr::Choose {
            out,
            player,
            options,
            kind,
            maximum: 1,
            ..
        },
        OperationIr::Capture { capture_tag, value },
    ] = operations.as_slice()
    else {
        return None;
    };
    let domain = matches!(
        (*kind, *capture_tag),
        (
            DecisionKind::CreatureType,
            crate::GATHERED_CREATURE_TYPES_CAPTURE
        ) | (DecisionKind::Color, crate::GATHERED_COLORS_CAPTURE)
    );
    (domain && item.value_type == ValueType::Player && item == player && out == value).then_some((
        *collection,
        *options,
        *capture_tag,
    ))
}

/// The same domain and chooser contract binds verification, public
/// continuation export and independent recipient admission.
#[must_use]
pub fn gathers_creature_types<Q, A, C>(program: &crate::ProgramIr<Q, A, C>) -> bool {
    gathers(
        program,
        crate::GATHERED_CREATURE_TYPES_CAPTURE,
        crate::SelectorKind::CreatureTypeOptions,
    )
}

#[must_use]
pub fn gathers_colors<Q, A, C>(program: &crate::ProgramIr<Q, A, C>) -> bool {
    gathers(
        program,
        crate::GATHERED_COLORS_CAPTURE,
        crate::SelectorKind::ColorOptions,
    )
}

fn gathers<Q, A, C>(
    program: &crate::ProgramIr<Q, A, C>,
    capture_tag: u16,
    selector: crate::SelectorKind,
) -> bool {
    use crate::{OperationIr, SelectorKind};
    let Some(index) = program
        .operations
        .iter()
        .position(|operation| matches!(operation, OperationIr::ForEach { .. }))
    else {
        return false;
    };
    let Some((collection, options, tag)) = public_visit(&program.operations[index]) else {
        return false;
    };
    let selected = |register, domain| {
        program.operations[..index].iter().any(|op| {
            matches!(op, OperationIr::Select { out, selector, inputs, .. }
                if *out == register && *selector == domain && inputs.is_empty())
        })
    };
    tag == capture_tag
        && selected(collection, SelectorKind::PlayersInTurnOrder)
        && selected(options, selector)
}
