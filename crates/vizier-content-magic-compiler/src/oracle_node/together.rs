//! Effects that happen together (rules 608.2f, 120.4). Each operation is
//! lowered by its own owner, and the proposals of all of them form one batch.
//!
//! The batch takes zone moves, damage, counter changes, life changes or token
//! creations, of one kind at a time. An action of the engine does not join a
//! batch.

use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, choice_prefix::read_only};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, PathStep};

/// Route simultaneous sacrifices to their shared choice procedure. Otherwise
/// lower each operation into one simultaneous batch.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    together: &ir::Operation,
    operations: &[ir::Operation],
) -> Lowered<()> {
    if operations
        .iter()
        .all(|one| matches!(one, ir::Operation::Sacrifice { .. }))
    {
        return super::sacrifice_pair::lower(lowering, scope, together, operations, None);
    }
    scope.emitter.open_block();
    let lowered = operations.iter().enumerate().try_for_each(|(index, one)| {
        lowering.at(PathStep::Index(index), |lowering| {
            super::operation::lower_operation(lowering, scope, one)
        })
    });
    let block = flatten(scope.emitter.close_block());
    lowered?;
    if let Some(block) = reads_before_taps(operations, block.clone()) {
        for operation in block {
            scope.emitter.push(operation);
        }
        return Ok(());
    }
    let mut kind = None;
    if !batches(&block, &mut kind) || kind.is_none() {
        return Err(lowering.refuse(
            "Operation",
            together,
            NodeCapability::Engine("no simultaneous batch of these effects"),
        ));
    }
    let block = capture_first(scope, block);
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: block,
    });
    Ok(())
}

/// A batch holds no capture. The reads of the block itself change nothing and
/// read no proposal, so they go before the batch when one of them captures.
/// Work: the operations of the block.
fn capture_first(scope: &mut Scope, block: Vec<Operation>) -> Vec<Operation> {
    if !block
        .iter()
        .any(|operation| matches!(operation, Operation::Capture { .. }))
    {
        return block;
    }
    let (reads, batch): (Vec<_>, Vec<_>) = block.into_iter().partition(read_only);
    for read in reads {
        scope.emitter.push(read);
    }
    batch
}

/// "Untap all tapped creatures and tap all untapped creatures": each set is
/// read before the first permanent changes (rule 608.2c). Tapping and phasing
/// are actions of the engine, which join no batch of proposals. Phasing in
/// reads the permanents as they were before the instruction. `None` is an
/// instruction of another shape. Work: the operations of the block.
fn reads_before_taps(
    operations: &[ir::Operation],
    block: Vec<Operation>,
) -> Option<Vec<Operation>> {
    let tapping = operations
        .iter()
        .all(|one| matches!(one, ir::Operation::SetTapped { .. }));
    let phasing = operations.iter().all(|one| {
        matches!(
            one,
            ir::Operation::KeywordEach {
                action: ir::ObjectKeywordAction::PhaseIn
                    | ir::ObjectKeywordAction::PhaseOut { until: None },
                ..
            }
        )
    });
    if !tapping && !phasing {
        return None;
    }
    let (actions, mut ordered): (Vec<_>, Vec<_>) = block
        .into_iter()
        .partition(|operation| matches!(operation, Operation::ApplyAction { .. }));
    if !ordered.iter().all(read_only) {
        return None;
    }
    ordered.extend(actions);
    Some(ordered)
}

/// "Put a +1/+1 counter and a lifelink counter on it" puts them all at once,
/// which is one event to a trigger (rule 603.2c). The proposals that the
/// instruction emitted after `held` form one batch. Work: those operations.
pub(super) fn join_placements(scope: &mut Scope, held: usize) {
    let block = flatten(scope.emitter.take_since(held));
    let mut kind = None;
    // A placement over a legal set emits its proposal inside a loop.
    // Flattening the individual batches must preserve their simultaneity.
    if batches(&block, &mut kind) && kind.is_some() {
        scope.emitter.put_back(vec![Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: block,
        }]);
    } else {
        scope.emitter.put_back(block);
    }
}

/// The operations of the block, with those of each batch inside it in their
/// place: one batch holds them all.
fn flatten(block: Vec<Operation>) -> Vec<Operation> {
    let mut flat = Vec::with_capacity(block.len());
    for mut operation in block {
        if let Operation::Simultaneous { operations, .. } = operation {
            flat.extend(flatten(operations));
            continue;
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &mut operation
        {
            *then_operations = flatten(std::mem::take(then_operations));
            *else_operations = flatten(std::mem::take(else_operations));
        }
        flat.push(operation);
    }
    flat
}

/// Whether one batch can hold the block: reads, and proposals of one kind.
fn batches(block: &[Operation], kind: &mut Option<ProposalKind>) -> bool {
    block.iter().all(|operation| {
        if let Operation::ProposeEvent { kind: proposed, .. } = operation {
            matches!(
                proposed,
                ProposalKind::ZoneMove
                    | ProposalKind::Damage
                    | ProposalKind::CounterChange
                    | ProposalKind::LifeChange
                    | ProposalKind::CreateToken
            ) && *kind.get_or_insert(*proposed) == *proposed
        } else if let Operation::ForEach { operations, .. } = operation {
            batches(operations, kind)
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            batches(then_operations, kind) && batches(else_operations, kind)
        } else {
            !matches!(operation, Operation::ApplyAction { .. }) && read_only(operation)
        }
    })
}
