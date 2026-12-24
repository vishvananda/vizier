//! Shared payment and resume checks for the waterbend decision.

use super::super::operation;
use super::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Payment, ProposalKind, Scope, ir};

/// The waterbend continuation resumes a controller draw followed by an
/// optional generic waterbend and a discard on decline. Both counts are
/// carried as operands; no other continuation or payer is implied.
pub(super) fn waterbend_discard(scope: &mut Scope, pair: &Payment<'_>) -> bool {
    if !pair.optional || !matches!(pair.player, ir::PlayerRef::AbilityController) {
        return false;
    }
    let (on_payment, declined) = if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    };
    if !on_payment.instructions.is_empty() {
        return false;
    }
    let [ir::CostPart::Waterbend(symbols)] = pair.cost.parts.as_slice() else {
        return false;
    };
    let [ir::ManaSymbol::Generic(cost @ 1..)] = symbols.as_slice() else {
        return false;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Discard {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(count),
                    random: false,
                },
            ..
        },
    ] = declined.instructions.as_slice()
    else {
        return false;
    };
    if *count < 1 || *count > i64::from(MAXIMUM_BOUNDED_ITEMS) {
        return false;
    }
    let controller = scope.controller();
    let cost = scope.emitter.constant(i64::from(*cost));
    let count = scope.emitter.constant(*count);
    operation::apply(
        scope,
        ActionKind::WaterbendOrDiscard,
        vec![controller, cost, count],
        MAXIMUM_BOUNDED_ITEMS,
    );
    true
}

/// The engine reconstructs this draw prefix before resuming waterbend.
/// Admit only that program, with the same player and the exact operands.
pub(in crate::oracle_node) fn waterbend_staged(program: &vizier_rules::Program) -> bool {
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: drawn,
            value: 1..,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_inputs,
        },
        Operation::ConstInt {
            out: cost,
            value: 1..,
        },
        Operation::ConstInt {
            out: discard,
            value: 1..,
        },
        Operation::ApplyAction {
            kind: ActionKind::WaterbendOrDiscard,
            inputs,
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    draw_inputs.as_slice() == [*player, *drawn] && inputs.as_slice() == [*player, *cost, *discard]
}
