//! Stage the source placement before a dependent amount or parity test.
use super::super::bindings::Resolution;
use super::{Extent, Scope, ir, movement, objects, players, propose, values, vocabulary};
use vizier_rules::{Capability, Operation, ProposalKind, RegionKind, ValueType};

/// Only the first instruction can stage a placement. The consumer must
/// finish the outer sequence without another decision or a bound target.
pub(in super::super) fn dependency(
    scope: &Scope,
    parent: Extent,
    position: usize,
    instructions: &[ir::Instruction],
) -> Option<vizier_rules::CounterKind> {
    if position != 0
        || parent != Extent::Whole
        || !scope.emitter.program_is_empty()
        || scope.bindings.announces()
        || !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
    {
        return None;
    }
    let [producer, consumer] = instructions else {
        return None;
    };
    let ir::Instruction::Effect {
        operation: ir::Operation::PutCounters { placements },
        ..
    } = producer
    else {
        return None;
    };
    if placements.len() != 1 {
        return None;
    }
    // A parity test counts all kinds or one kind after the placement.
    // The placement itself still uses the counter named by its producer.
    if let ir::Instruction::If {
        condition:
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter:
                    ir::ObjectFilter::Counters {
                        comparison: ir::Comparison::SameParity | ir::Comparison::DifferentParity,
                        value: ir::Expr::Constant(_),
                        ..
                    },
            },
        ..
    } = consumer
    {
        return vocabulary::resolved_counter(&placements[0].kind);
    }
    let ir::Instruction::Effect { operation, .. } = consumer else {
        return None;
    };
    counter_dependency(operation)
}

/// These consumers use the committed count as a scalar, with no other
/// decision or binding between the proposal and the read.
fn counter_dependency(operation: &ir::Operation) -> Option<vizier_rules::CounterKind> {
    let (players, amount) = if let ir::Operation::Draw { players, amount }
    | ir::Operation::Mill { players, amount } = operation
    {
        (players, amount)
    } else if let ir::Operation::CreateTokens {
        players, tokens, ..
    } = operation
        && let [token] = tokens.as_slice()
    {
        (players, &token.amount)
    } else {
        return None;
    };
    if !players::is_controller(players) {
        return None;
    }
    values::source_counter_read(amount)
}

/// A later amount can read the source even if it has left (CR 608.2h).
/// Guard only the placement. Keep the object and kind outside the branch
/// so the next instruction can read the same incarnation after replacements.
pub(super) fn place_before_count(
    scope: &mut Scope,
    placement: &ir::CounterPlacement,
) -> Option<()> {
    let required = scope.source_count_dependency?;
    if placement.selection.is_some()
        || !matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return None;
    }
    let kind = vocabulary::resolved_counter(&placement.kind)?;
    if kind != required {
        return None;
    }
    let ir::Expr::Constant(amount @ 1..) = placement.amount else {
        return None;
    };
    let object = scope.source_object()?;
    let counter = scope.emitter.constant(kind.runtime_tag());
    let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: present,
        kind: vizier_rules::QueryKind::ObjectInRegion,
        inputs: vec![object, battlefield],
    });
    scope.emitter.open_block();
    let recipient = objects::as_target(scope, object);
    let quantity = scope.emitter.constant(amount);
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[recipient, counter, quantity],
    );
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: present,
        then_operations,
        else_operations: Vec::new(),
    });
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(kind));
    scope.source_counter_placement = Some((kind, object, counter));
    Some(())
}
