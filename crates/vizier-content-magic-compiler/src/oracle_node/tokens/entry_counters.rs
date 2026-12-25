//! Counters that the instruction puts on a token as it enters (rule 122.6a).

use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::emit::Mark;
use super::super::{NodeCapability, vocabulary};
use super::ir;

pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<(Register, Register)> {
    let kind = vocabulary::counter_kind(lowering, kind)?;
    let amount = super::count(lowering, scope, amount)?;
    Ok((scope.emitter.constant(kind.runtime_tag()), amount))
}

/// Make the one creation after `first` a creation with these counters. Such
/// a creation names no set of created tokens.
pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    first: Mark,
    (kind, amount): (Register, Register),
) -> Lowered<()> {
    // A creation with more operands states how its tokens enter.
    let counted = |emitted: &Operation| {
        let Operation::ProposeEvent {
            kind: proposed,
            inputs,
        } = emitted
        else {
            return None;
        };
        let (copied, stated) = match inputs.as_slice() {
            [definition, player, count] if *proposed == ProposalKind::CreateToken => {
                (None, [*definition, *player, *count])
            }
            [object, definition, player, count] if *proposed == ProposalKind::CreateTokenCopy => {
                (Some(*object), [*definition, *player, *count])
            }
            [..] => return None,
        };
        let mut inputs = stated.to_vec();
        inputs.extend([kind, amount]);
        inputs.extend(copied);
        Some(Operation::ApplyAction {
            kind: ActionKind::CreateTokensWithEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        })
    };
    if !scope.emitter.replace_sole_since(first, counted) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("counters on the tokens of this creation"),
        ));
    }
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CreateTokensWithEntryCounters,
    ));
    scope.emitter.require(Capability::CounterChangeProposal);
    if let Some(result) = scope.result {
        scope.creations.remove(&result);
    }
    Ok(())
}
