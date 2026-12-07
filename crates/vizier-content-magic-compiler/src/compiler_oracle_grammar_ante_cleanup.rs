//! Ante the source, then move the payer's other ante cards and draw.

use oracle_ir_grammar::model::ir;

use super::{Lowered, activation, payment, unannounced, unrestricted_activation};
use ir::{
    CostObjectAction, CostObjectView, CostPart, EventZone, Expr::Constant, Instruction,
    MovementDestination, ObjectFilter, ObjectKind, ObjectPhase, ObjectRef, ObjectSet, Operation,
    PaymentRef, PlayerRef::AbilityController, PlayerSet::One, ResultId, ZoneScope,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [CostPart::TapSymbol])
    {
        return None;
    }
    let (AbilityController, payment, crate::ResolutionPaymentOutcome::Paid, branch) =
        payment::payment_branch(&body.instructions, false)?
    else {
        return None;
    };
    if !matches!(
        payment.parts.as_slice(),
        [CostPart::ObjectAction {
            action: CostObjectAction::Ante,
            objects: ObjectSet::One(ObjectRef::Source),
        }]
    ) {
        return None;
    }
    let [Instruction::Effect { result: paid, .. }, _] = body.instructions.as_slice() else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            scope: ZoneScope::Shared(EventZone::Ante),
                            filter: ObjectFilter::AllOf(filters),
                        },
                    destination: MovementDestination::OwnersGraveyard(arrival),
                    qualifiers,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Constant(draw),
                },
            ..
        },
    ] = branch.instructions.as_slice()
    else {
        return None;
    };
    let [left, right] = filters.as_slice() else {
        return None;
    };
    let payer_owned =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::OwnedBy(One(AbilityController)));
    if !((payer_owned(left) && excludes_ante_receipt(right, paid))
        || (payer_owned(right) && excludes_ante_receipt(left, paid)))
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !qualifiers.is_empty()
        || *draw <= 0
    {
        return None;
    }
    Some(crate::compiler_ante::ante_source_then_owned_cleanup(
        activation::fixed_activation(cost, limits)?,
        *draw,
    ))
}

fn excludes_ante_receipt(filter: &ObjectFilter, paid: &ResultId) -> bool {
    let ObjectFilter::Not(filter) = filter else {
        return false;
    };
    matches!(filter.as_ref(), ObjectFilter::InSet(objects) if matches!(&**objects, ObjectSet::CostObjects {
        payment: PaymentRef::Resolution(receipt), component, view: CostObjectView::Performed,
        phase: ObjectPhase::After,
    } if receipt.0 == paid.0 && component.as_slice() == [0]))
}
