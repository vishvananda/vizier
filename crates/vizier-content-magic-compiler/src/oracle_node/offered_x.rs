//! "You may pay {X}. If you do, ...": the payer chooses X while paying
//! (rules 107.3f and 118.12). The consequence reads the paid X.
use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{self, Payment};
use oracle_ir_grammar::model::ir;
use vizier_rules::ValueType;

/// Whether the payment that starts `instructions` leaves X to the payer.
pub(super) fn is_offered(instructions: &[ir::Instruction]) -> bool {
    matches!(instructions.first(),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::PayCost { cost, .. },
            ..
        }) if matches!(cost.parts.as_slice(), [ir::CostPart::ManaWithX { x: None, .. }]))
}

/// `None` when the offered cost does not leave X to the payer.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    sole: bool,
) -> Option<Lowered<()>> {
    // A bound on X makes the payment an instruction of its own.
    if let Some(result) = super::join_forces::bounded(lowering, scope, operation, pair) {
        return Some(result);
    }
    let [ir::CostPart::ManaWithX { mana, x: None }] = pair.cost.parts.as_slice() else {
        return None;
    };
    // The resolution stage pays X alone and opens the resolution. Another
    // payment is made where it stands.
    let staged = matches!(mana.as_slice(), [ir::ManaSymbol::X])
        && sole
        && scope.resolution == Resolution::Triggered
        && scope.payment.is_none()
        && !scope.final_step
        // That stage takes no announced target. The payment in place does.
        && !scope.bindings.announces();
    if !staged {
        return Some(super::join_forces::offered(
            lowering, scope, operation, pair,
        ));
    }
    let gap = if !pair.optional || pair.negated || !pair.otherwise.instructions.is_empty() {
        Some("offered X without an if-you-do consequence")
    } else if !matches!(pair.player, ir::PlayerRef::AbilityController) {
        Some("offered X paid by another player")
    } else if scope.variable_x || scope.bindings.announced_x.is_some() {
        Some("offered X beside an announced X")
    } else {
        None
    };
    Some(match gap {
        Some(gap) => Err(lowering.refuse("Operation", operation, NodeCapability::Slot(gap))),
        None => offer(lowering, scope, operation, pair),
    })
}

fn offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Lowered<()> {
    scope.variable_x = true;
    scope.offered_x = Some(pair.receipt);
    let consequence = flow::payment_effect(lowering, scope, operation, pair.then, false, false);
    scope.variable_x = false;
    scope.offered_x = None;
    consequence?;
    // The resolution binds its variables to the integer parameters in order,
    // so the paid X must be the only one.
    let integers = scope
        .emitter
        .parameters()
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Int)
        .count();
    if scope.bindings.announced_x.is_none() || integers != 1 {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("offered X consumer"),
        ));
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::AnyAmount,
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}
