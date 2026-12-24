//! A player can pay a resolution cost by putting the top card of their
//! own library into the ante (rule 407). Payment is a choice by the
//! announced opponent. Its declined continuation is lowered separately.

use super::{Lowered, Lowering, NodeCapability, Payment, Resolution, Scope};
use crate::oracle_node::{body, objects};
use oracle_ir_grammar::model::ir;

fn payer(player: &ir::PlayerRef) -> bool {
    matches!(
        player,
        ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn ante_cost(cost: &ir::Cost) -> bool {
    let [ir::CostPart::PlayerAction { player, body }] = cost.parts.as_slice() else {
        return false;
    };
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return false;
    };
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::Ante(arrival),
        qualifiers,
    } = operation
    else {
        return false;
    };
    payer(player)
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(objects::prefix(objects),Ok((owner,1)) if payer(owner))
}

pub(in crate::oracle_node) fn supports(scope: &Scope, targets: &[crate::TargetSpec]) -> bool {
    scope.resolution == Resolution::Activated
        && targets
            == [crate::ability_spec::one(
                crate::TargetSpecPredicate::OpponentPlayer,
            )]
        && scope.controller_sacrifice.is_none()
        && scope.continuous.is_empty()
        && scope.payment_alternate.is_none()
        && scope.scheduled.as_ref().is_some_and(|part| {
            matches!(
                part.role,
                crate::oracle_node::group::PartRole::RandomOutcome
            )
        })
        && scope.payment.as_ref().is_some_and(|payment| {
            payment.payer == (crate::TriggerPlayer::TargetPlayer { target_group: 1 })
                && matches!(
                    payment.cost,
                    crate::ResolutionPaymentCostSpec::AnteTopCardOfLibrary
                )
                && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
                && payment.repetition == crate::ResolutionPaymentRepetition::Once
                && payment.preparation_effects.is_empty()
                && payment.alternate_effects.is_empty()
        })
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    if scope.resolution != Resolution::Activated
        || scope.payment.is_some()
        || scope.scheduled.is_some()
        || scope.payment_alternate.is_some()
        || !pair.optional
        || !payer(pair.player)
        || !ante_cost(pair.cost)
    {
        return None;
    }
    let (accepted, declined) = if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    };
    let target = scope.bindings.single_target()?;
    if !accepted.instructions.is_empty()
        || !scope.bindings.opponent_targets.contains(&target.register)
        || !scope.emitter.validated_target_prefix(target.register)
    {
        return None;
    }
    scope.payment = Some(crate::ResolutionPaymentSpec {
        payer: crate::TriggerPlayer::TargetPlayer { target_group: 1 },
        cost: crate::ResolutionPaymentCostSpec::AnteTopCardOfLibrary,
        effect_on: crate::ResolutionPaymentOutcome::Declined,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Some(lowering.field("declined", |l| {
        body::lower_sequence(l, scope, declined)?;
        if scope.scheduled.is_none() || scope.called_flip.is_some() {
            return Err(l.refuse(
                "Program",
                declined,
                NodeCapability::Binding("declined payment outcome"),
            ));
        }
        Ok(())
    }))
}
