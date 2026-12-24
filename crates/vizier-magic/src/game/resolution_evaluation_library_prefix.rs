//! Output-free committed instructions preceding a library decision.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::{ActionKind, Operation};

pub(super) fn committed(operation: &Operation) -> bool {
    super::super::committed_prefix_operation(operation)
        || matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop | ActionKind::RevealHandDiscardByChooser,
                ..
            }
        )
}

/// A pending draw may follow a placement on the original source, or
/// be the first effect in a life-total branch. Only the former has a
/// committed mutation. That mutation cannot change battlefield presence,
/// and we read the actual counter total from the resulting graph.
pub(super) fn stable_draw_branch(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ProposalKind, QueryKind, RegionKind};
    match program.operations.as_slice() {
        [
            Operation::ConstInt { out: kind, .. },
            Operation::ResolveRegion {
                kind: RegionKind::Battlefield,
                owner: None,
                out: region,
            },
            Operation::Query {
                kind: QueryKind::ObjectInRegion,
                inputs: present,
                out: guard,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: counted,
                out: total,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs,
            },
            Operation::Return,
        ] => {
            let [
                Operation::AsTarget {
                    input: object,
                    out: target,
                },
                Operation::ConstInt {
                    out: quantity,
                    value: 1..,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: placement,
                },
            ] = then_operations.as_slice()
            else {
                return false;
            };
            else_operations.is_empty()
                && guard == condition
                && present.as_slice() == [*object, *region]
                && placement.as_slice() == [*target, *kind, *quantity]
                && counted.as_slice() == [*object, *kind]
                && matches!(inputs.as_slice(), [player, n] if n == total
                    && program.parameters.as_slice() == [*object, *player])
        }
        [
            Operation::Query {
                kind: QueryKind::PlayerLifeTotal,
                out: life,
                inputs: first,
            },
            Operation::Query {
                kind: QueryKind::PlayerStartingLife,
                out: start,
                inputs: second,
            },
            Operation::CompareInt {
                out: guard,
                left,
                right,
                ..
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] => {
            let [player] = program.parameters.as_slice() else {
                return false;
            };
            first.as_slice() == [*player]
                && second == first
                && left == life
                && right == start
                && guard == condition
                && matches!(then_operations.as_slice(), [
                    Operation::ConstInt { out, value: 1 },
                    Operation::ProposeEvent { kind: ProposalKind::Draw, inputs },
                ] if inputs.as_slice() == [*player, *out])
                && matches!(else_operations.as_slice(), [
                    Operation::ConstInt { out, .. },
                    Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs },
                ] if inputs.as_slice() == [*player, *out])
        }
        _ => false,
    }
}

/// Follow the production conditional cursor, never a loop or simultaneous group.
/// Inside a branch, permit only pure instructions, a terminal library
/// action or the output-free proposals covered by the draw proof above.
/// Never recompute a historical query within a branch.
pub(super) fn instruction<'a>(
    program: &'a vizier_rules::Program,
    evaluation: &crate::state::ProgramEvaluation,
    conditional: bool,
    draw_branch: bool,
) -> Result<&'a Operation, crate::game::EngineFault> {
    use crate::game::EngineFault;
    let cursor = &evaluation.continuation.cursor;
    let (operations, index) = if let Some(frame) = cursor.frames.last() {
        if !(conditional || draw_branch)
            || cursor
                .frames
                .iter()
                .any(|frame| frame.iteration.is_some() || frame.group.is_some())
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let block = crate::game::evaluator::sequence::block_at(&program.operations, &frame.path)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        // Emitting the counter proposal pauses at the end of its branch.
        // The next resume retires that frame before charging the count query.
        if draw_branch && cursor.frames.len() == 1 && frame.next as usize == block.len() {
            return program
                .operations
                .get(cursor.root_next as usize)
                .ok_or(EngineFault::InvalidInFlightCursor);
        }
        (block, frame.next)
    } else {
        (program.operations.as_slice(), cursor.root_next)
    };
    let operation = operations
        .get(index as usize)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if !cursor.frames.is_empty()
        && (matches!(operation, Operation::Query { .. })
            || !(super::super::read_only_operation(operation)
                || (draw_branch
                    && matches!(
                        operation,
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::CounterChange
                                | vizier_rules::ProposalKind::Draw,
                            ..
                        }
                    ))
                || super::terminal_operation(super::Family::LibraryChoice, operation)
                || matches!(operation, Operation::If { .. })))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(operation)
}
