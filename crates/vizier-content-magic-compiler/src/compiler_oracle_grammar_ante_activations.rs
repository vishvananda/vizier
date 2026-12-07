//! Optional target-player ante payments with a decliner's coin result.

use oracle_ir_grammar::model::ir;

use super::{
    Lowered, activation, coin_flip, single_announced_target, single_operation, spell_program,
};
use crate::TargetSpecPredicate;

pub(super) fn exile_ownership_payment(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, CostPart, EventZone, Expr::Constant, Instruction::Effect, MovementDestination,
        ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
        TargetSlot,
    };

    let target = super::single_target(announcement)?;
    if target.players.is_some()
        || !super::target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield)
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([
        ObjectFilter::OwnedBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
        ObjectFilter::Not(excluded),
    ]
    | [
        ObjectFilter::Not(excluded),
        ObjectFilter::OwnedBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
    ]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), ObjectFilter::Token) {
        return None;
    }

    let [
        Effect {
            result: exile,
            operation:
                Operation::Move {
                    objects: ObjectSet::Union(inputs),
                    destination:
                        MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
        Effect {
            result: payment,
            operation:
                Operation::PayCost {
                    player: PlayerRef::OwnerOf(payer_card),
                    cost: payment_cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: Condition::PaymentChosen(chosen),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let is_target = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    };
    if !matches!(
        inputs.as_slice(),
        [ObjectSet::One(ObjectRef::Source), ObjectSet::One(target)]
        | [ObjectSet::One(target), ObjectSet::One(ObjectRef::Source)]
            if is_target(target)
    ) || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
        || !is_target(payer_card)
        || chosen.0 != payment.0
    {
        return None;
    }
    let [CostPart::Life(Constant(life))] = payment_cost.parts.as_slice() else {
        return None;
    };
    let from_exile = |object: &ObjectRef, is_departure: fn(&ObjectRef) -> bool| {
        matches!(object, ObjectRef::MoveArrivalFrom { result, departure, zone: EventZone::Exile }
            if result.0 == exile.0 && is_departure(departure))
    };
    let is_source = |object: &ObjectRef| matches!(object, ObjectRef::Source);
    let Operation::Move {
        objects:
            ObjectSet::InZone {
                objects,
                zone: EventZone::Exile,
            },
        destination: MovementDestination::OwnersGraveyard(arrival),
        qualifiers,
    } = single_operation(then)?
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::One(source) if from_exile(source, is_source))
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }

    let [
        Effect {
            operation:
                Operation::AssignOwner {
                    object: source,
                    owner: PlayerRef::OwnerOf(target),
                },
            ..
        },
        Effect {
            operation:
                Operation::AssignOwner {
                    object: other,
                    owner: PlayerRef::AbilityController,
                },
            ..
        },
    ] = otherwise.instructions.as_slice()
    else {
        return None;
    };
    if !from_exile(source, is_source) || !is_target(target) || !from_exile(other, is_target) {
        return None;
    }
    let (activation, None) = activation::fixed_cost(cost, limits)? else {
        return None;
    };
    Some(crate::compiler_ante::exile_ownership_payment(
        activation,
        u16::try_from(*life).ok()?,
    ))
}

pub(super) fn target_ante_or_flip(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, CostPart, Instruction, KeywordAction, ObjectFilter, Operation, PlayerRef,
        PlayerSet,
    };
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player) || !matches!(target.filter, ObjectFilter::Any)
    {
        return None;
    }
    let predicate = match &target.players {
        None => TargetSpecPredicate::Player,
        Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController)) => {
            TargetSpecPredicate::OpponentPlayer
        }
        Some(_) => return None,
    };
    let player = PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let is_target = |player: &PlayerRef| {
        matches!(
            player,
            PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    };
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: offered_player,
                    cost: paid,
                    optional: true,
                },
            result,
        },
        Instruction::If {
            condition: Condition::Not(condition),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        CostPart::PlayerAction {
            player: actor,
            body: ante,
        },
    ] = paid.parts.as_slice()
    else {
        return None;
    };
    if !is_target(offered_player)
        || !is_target(actor)
        || !spell_program::ante_top_card(single_operation(ante)?, &player)
        || !matches!(condition.as_ref(), Condition::PaymentChosen(paid) if paid.0 == result.0)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let (won, lost) = coin_flip::called_flip(then)?;
    if !matches!(single_operation(won)?, Operation::Keyword {
        actor: PlayerSet::One(loser), action: KeywordAction::LoseGame,
    } if is_target(loser))
        || !matches!(
            single_operation(lost)?,
            Operation::Keyword {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action: KeywordAction::LoseGame,
            }
        )
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional.is_some() {
        return None;
    }
    Some(crate::compiler_ante::target_ante_or_flip(
        activation, predicate,
    ))
}

pub(super) fn target_life_or_random_ownership_exchange(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        CostPart, ExchangeKind, Expr::Constant, Instruction, MovementDestination, ObjectFilter,
        ObjectRef, ObjectSet, Operand, Operation, PlayerRef, PlayerSet, TargetKind, TargetSlot,
    };

    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
        || !super::unrestricted_activation(limits)
        || !matches!(
            cost.parts.as_slice(),
            [
                CostPart::TapSymbol,
                CostPart::Sacrifice {
                    objects: ObjectSet::One(ObjectRef::Source),
                    choose: None
                },
            ]
        )
    {
        return None;
    }
    let (
        PlayerRef::Target {
            slot: TargetSlot(0),
            index: 0,
        },
        paid,
        crate::ResolutionPaymentOutcome::Declined,
        branch,
    ) = super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [CostPart::Life(Constant(amount))] = paid.parts.as_slice() else {
        return None;
    };
    let [
        Instruction::Effect {
            result: observed,
            operation:
                Operation::RevealFromHand {
                    actor:
                        PlayerSet::One(PlayerRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        }),
                    cards: ObjectFilter::Any,
                    count: Some(Constant(1)),
                    at_random: true,
                },
        },
        Instruction::Effect {
            operation:
                Operation::Exchange {
                    kind: ExchangeKind::Ownership,
                    first,
                    second,
                    until: None,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(to_hand),
                    destination:
                        MovementDestination::Hand {
                            player: PlayerRef::AbilityController,
                            arrival: hand,
                        },
                    qualifiers: hand_qualifiers,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::One(to_graveyard),
                    destination: MovementDestination::OwnersGraveyard(graveyard),
                    qualifiers: graveyard_qualifiers,
                },
            ..
        },
    ] = branch.instructions.as_slice()
    else {
        return None;
    };
    let observed_card = |object: &ObjectRef| {
        matches!(object, ObjectRef::Query { objects, index: 0 }
            if matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == observed.0))
    };
    let current_source = |object: &ObjectRef| matches!(object, ObjectRef::CurrentCard(source) if matches!(source.as_ref(), ObjectRef::Source));
    if !matches!(first.as_ref(), Operand::Object(object) if observed_card(object))
        || !matches!(second.as_ref(), Operand::Object(object) if current_source(object))
        || !observed_card(to_hand)
        || !current_source(to_graveyard)
        || !hand.counters.is_empty()
        || !hand.states.is_empty()
        || !graveyard.counters.is_empty()
        || !graveyard.states.is_empty()
        || !hand_qualifiers.is_empty()
        || !graveyard_qualifiers.is_empty()
    {
        return None;
    }
    let amount = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    Some(
        crate::compiler_ante::target_pay_life_or_exchange_random_hand(
            activation::fixed_activation(cost, limits)?,
            amount,
        ),
    )
}
