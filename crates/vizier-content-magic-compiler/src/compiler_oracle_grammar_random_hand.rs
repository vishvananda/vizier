//! Public revelation and its subsequent chance selection or optional payment.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, activation, payment, single_announced_target, single_operation};
use ir::{
    Count, EventZone, Expr, Instruction, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet,
    Operation, PlayerRef, PlayerSet, PlayerSet::One, ResultId, ZoneScope,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player) || !matches!(target.filter, Filter::Any) {
        return None;
    }
    let activation = activation::fixed_activation(cost, limits)?;
    if activation.timing != crate::ActivationTiming::ControllerTurn {
        return None;
    }
    match &target.players {
        Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
            if random_creature(single_operation(body)?) =>
        {
            Some(crate::compiler_discard::random_creature_discard(activation))
        }
        Some(PlayerSet::All) | None if random_reveal_payment(body) => {
            Some(crate::compiler_discard::random_card_payment(activation))
        }
        _ => None,
    }
}

fn target_player(player: &PlayerRef) -> bool {
    matches!(
        player,
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn target_hand(objects: &ObjectSet) -> bool {
    matches!(objects, ObjectSet::Zone {
        kind: ObjectKind::Card, scope: ZoneScope::Players { players: One(player), zone: EventZone::Hand },
        filter: Filter::Any,
    } if target_player(player))
}

fn random_creature(operation: &Operation) -> bool {
    let Operation::InOrder(operations) = operation else {
        return false;
    };
    let [
        Operation::Reveal { objects: revealed },
        Operation::WithSelections { action, steps },
    ] = operations.as_slice()
    else {
        return false;
    };
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Chance,
            count: Count::AsManyAsCan(Expr::Constant(1)),
            constraints,
            objects:
                ObjectSet::Matching {
                    objects,
                    filter: Filter::CardType(CardType::Creature),
                },
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    constraints.is_empty()
        && target_hand(revealed)
        && target_hand(objects)
        && matches!(action.as_ref(), Operation::DiscardObjects {
            objects: ObjectSet::Prepared(selected),
        } if binding.0 == selected.0)
}

fn random_reveal_payment(body: &ir::Program) -> bool {
    let [
        Instruction::Effect {
            operation:
                Operation::RevealFromHand {
                    actor: One(target),
                    at_random: true,
                    cards: Filter::Any,
                    count: Some(Expr::Constant(1)),
                },
            result,
        },
        land,
        other,
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    target_player(target)
        && conditional_payment(land, result, true)
        && conditional_payment(other, result, false)
}

fn conditional_payment(instruction: &Instruction, revealed: &ResultId, land: bool) -> bool {
    let Instruction::If {
        condition:
            ir::Condition::Compare {
                left: Expr::CountObjects(counted),
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: Expr::Constant(1),
                    },
            },
        then,
        otherwise,
    } = instruction
    else {
        return false;
    };
    let ObjectSet::Matching { objects, filter } = counted.as_ref() else {
        return false;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == revealed.0)
    {
        return false;
    }
    let Some((payer, cost, crate::ResolutionPaymentOutcome::Declined, declined)) =
        payment::optional_payment(&then.instructions)
    else {
        return false;
    };
    let [ir::CostPart::Life(amount)] = cost.parts.as_slice() else {
        return false;
    };
    if !target_player(payer)
        || !matches!(
            single_operation(declined),
            Some(Operation::DiscardObjects {
                objects: ObjectSet::Earlier {
                    what: ir::EarlierObjects::Revealed,
                    by: None
                },
            })
        )
    {
        return false;
    }
    if land {
        return matches!(filter, Filter::CardType(CardType::Land))
            && matches!(amount, Expr::Constant(1));
    }
    matches!(filter, Filter::Not(excluded) if matches!(excluded.as_ref(), Filter::CardType(CardType::Land)))
        && matches!(amount, Expr::ObjectProperty {
            object: ObjectRef::Query { objects, index: 0 },
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        } if matches!(objects.as_ref(), ObjectSet::Observed(result) if result.0 == revealed.0))
}
