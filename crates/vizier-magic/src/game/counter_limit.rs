//! "This ability can't cause the total number of counters on this creature to
//! be greater than four." The ability limits the number that it puts, and the
//! limit also holds for the number after the replacements of that event (CR
//! 101.2): a doubled placement stops at the limit.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{Operation, Program, ProposalKind, QueryKind, Register};

use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::{EngineFault, source_counter};
use crate::state::{
    CounterKindId, GameInt, MagicEventKind, MagicState, ObjectReference, ObjectRole,
};
use vizier_core::ObjectId;

struct Limit {
    object: ObjectId,
    kind: CounterKindId,
    total: GameInt,
}

/// Hold one counter event of the resolving ability to its limit, after the
/// replacements. Counters that are already there stay.
pub(super) fn hold(
    state: &MagicState,
    environment: RulesEnvironment<'_>,
    event: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    let MagicEventKind::ObjectCounterChanged {
        object,
        kind,
        before,
        after,
        ..
    } = event
    else {
        return Ok(());
    };
    if after <= before {
        return Ok(());
    }
    let query = environment
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    if let Some(limit) = resolving(query)?
        && limit.object == *object
        && limit.kind == *kind
    {
        *after = (*after).min(limit.total).max(*before);
    }
    Ok(())
}

fn resolving(query: RulesQuery<'_>) -> Result<Option<Limit>, EngineFault> {
    let Some(ObjectReference::Live(stack)) = query.active_flow().stack.resolving.as_ref() else {
        return Ok(None);
    };
    let Some(ObjectRole::StackAbility(ability)) = query.object(*stack).map(|value| &value.role)
    else {
        return Ok(None);
    };
    let ObjectReference::Live(object) = ability.source else {
        return Ok(None);
    };
    let program = query
        .pack
        .catalog()
        .program(ability.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let Some((tag, total)) = stated(program) else {
        return Ok(None);
    };
    let kind = source_counter::kind_id_from_runtime_tag(tag).ok_or(EngineFault::AbilityProgram)?;
    Ok(Some(Limit {
        object,
        kind,
        total: GameInt::from(total),
    }))
}

/// The counter kind and the limit of a program that puts no more counters than
/// the number that its source lacks: the proposed amount is the amount less
/// its excess over the limit less the counters there.
fn stated(program: &Program) -> Option<(i64, i64)> {
    let operations = &program.operations;
    let constant = |wanted: Register| {
        operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && *out == wanted
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let difference = |wanted: Register| {
        operations.iter().find_map(|operation| {
            if let Operation::CheckedSubtractFloorZero { out, left, right } = operation
                && *out == wanted
            {
                Some((*left, *right))
            } else {
                None
            }
        })
    };
    let [source, tag, bounded] = operations.iter().find_map(|operation| {
        if let Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } = operation
        {
            <[Register; 3]>::try_from(inputs.as_slice()).ok()
        } else {
            None
        }
    })?;
    let (amount, excess) = difference(bounded)?;
    let (of, remaining) = difference(excess)?;
    let (total, current) = difference(remaining)?;
    let counted = operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query { out, kind: QueryKind::ObjectCounterCount, inputs }
                if *out == current && inputs.as_slice() == [source, tag]
        )
    });
    (amount == of && counted)
        .then(|| constant(tag).zip(constant(total)))
        .flatten()
}
