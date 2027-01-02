//! The payment that exiles the tokens of a resolution, with a counter for each.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    Lowered, Lowering, NodeCapability, Operation, Payment, ProposalKind, Resolution, Scope, branch,
    ir,
};

/// A resolution object payment supplies the number actually moved. The
/// branch is lowered by its own instruction owners; the deployed payment
/// continuation accepts precisely a source counter proposal using that count.
pub(super) fn moved_token_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if scope.resolution == Resolution::Triggered
        && pair.optional
        && !pair.negated
        && matches!(pair.player, ir::PlayerRef::AbilityController)
        && pair.otherwise.instructions.is_empty()
        && !scope.bindings.announces()
        && scope.source_event
        && scope.payment.is_none()
        && let [part] = pair.cost.parts.as_slice()
        && let Some(cost) = super::super::cost::created_token_exile(part)
    {
        return Some(pay_moved_tokens(lowering, scope, operation, pair, cost));
    }
    None
}

fn pay_moved_tokens(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    cost: crate::ResolutionPaymentCostSpec,
) -> Lowered<()> {
    let source = scope.source().ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("payment source"),
        )
    })?;
    scope.moved_payment_count = Some((pair.receipt, None));
    let lowered = branch(lowering, scope, "then", pair.then);
    let receipt = scope.moved_payment_count.take();
    let operations = lowered?;
    let valid = if let (
        Some((_, Some(amount))),
        [
            Operation::ConstInt { out: kind, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
        ],
    ) = (receipt, operations.as_slice())
    {
        inputs.as_slice() == [source, *kind, amount]
    } else {
        false
    };
    if !valid {
        return Err(lowering.refuse(
            "Program",
            pair.then,
            NodeCapability::Engine("moved payment counter continuation"),
        ));
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}
