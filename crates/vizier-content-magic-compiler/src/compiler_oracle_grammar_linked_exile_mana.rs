//! Remember activation payments, linked to the exact card the cost exiled.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, activation, counters, single_operation, unannounced, unrestricted_activation,
};
use crate::{ActivationCondition, ActivationConditionValue, CounterKind, SourceCounterCostSpec};
use ir::{
    Change, Condition, CostPart, EventZone, Expr::Constant, Instruction, ObjectFilter as Filter,
    ObjectRef, ObjectRef::Source, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet,
    ResultId,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    remember(cost, limits, body).or_else(|| restore(cost, limits, body))
}

fn remember(cost: &ir::Cost, limits: &ir::ActivationLimits, body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: AbilityController,
                    cost: payment,
                    optional: true,
                },
        },
        Instruction::If {
            condition: Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
        Instruction::Effect {
            operation: place, ..
        },
        Instruction::Effect {
            operation: Operation::Note(ir::NoteKind::ManaSpent { amount: true }),
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != paid.0
        || !otherwise.instructions.is_empty()
        || !exiles_one_nonland_from_hand(payment)
        || !grants_cast_of_paid_exile(single_operation(then)?, result)
        || !matches!(
            counters::placement(place)?,
            (ObjectSet::One(Source), CounterKind::Charge, 1)
        )
        || !matches!(cost.parts.as_slice(), [CostPart::Mana(symbols), CostPart::TapSymbol]
             if matches!(symbols.as_slice(), [ir::ManaSymbol::X]))
    {
        return None;
    }

    let mut limits = limits.clone();
    let Some(Condition::ObjectMatches {
        object: Source,
        filter:
            Filter::Counters {
                kind: Some(kind),
                comparison: ir::Comparison::Equal,
                value: Constant(0),
            },
    }) = limits.condition.take()
    else {
        return None;
    };
    if super::permanents::counter(&kind)? != CounterKind::Charge {
        return None;
    }
    let mut activation = activation::chosen_x_activation(cost, &limits)?;
    activation.conditions.push(ActivationCondition {
        value: ActivationConditionValue::SourceCounterCount(CounterKind::Charge),
        comparison: vizier_rules::IntegerComparison::Equal,
        operand: 0,
    });
    Some(crate::compiler_linked_exile_mana::remember(activation))
}

fn exiles_one_nonland_from_hand(payment: &ir::Cost) -> bool {
    let [
        CostPart::Move {
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
            selections,
        },
    ] = payment.parts.as_slice()
    else {
        return false;
    };
    arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(selections.as_slice(), [ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(Constant(1))),
            objects: ObjectSet::Zone {
                kind: ir::ObjectKind::Card,
                scope: ir::ZoneScope::Players { players: PlayerSet::One(AbilityController), zone: EventZone::Hand },
                filter: Filter::Not(land),
            },
        }] if matches!(land.as_ref(), Filter::CardType(CardType::Land)))
}

fn grants_cast_of_paid_exile(operation: &Operation, payment: &ResultId) -> bool {
    let Operation::CreateContinuousEffect {
        source: Source,
        affected: ir::EffectSubjects::Players(PlayerSet::One(AbilityController)),
        changes,
        duration: ir::Duration::WhileExiled(until),
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    let [
        Change::PlayerRule(ir::PlayerRule::PlayPermission {
            cards: ObjectSet::One(card),
            origins: ir::CardPlayOrigins(origins),
            action: ir::CardPlayAction::CastSpell,
            filter: Filter::Any,
            terms: None,
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return false;
    };
    matches!(origins.as_slice(), [EventZone::Exile])
        && paid_object(card, payment)
        && paid_object(until, payment)
}

fn paid_object(card: &ObjectRef, payment: &ResultId) -> bool {
    matches!(card, ObjectRef::Query { objects, index: 0 }
        if matches!(objects.as_ref(), ObjectSet::CostObjects {
            payment: ir::PaymentRef::Resolution(paid),
            component,
            view: ir::CostObjectView::Performed,
            phase: ir::ObjectPhase::After,
        } if paid.0 == payment.0 && component.as_slice() == [0]))
}

fn restore(cost: &ir::Cost, limits: &ir::ActivationLimits, body: &ir::Program) -> Option<Lowered> {
    if !unrestricted_activation(limits)
        || !matches!(
            single_operation(body)?,
            Operation::AddMana {
                players: PlayerSet::One(AbilityController),
                mana: ir::ManaProduction::LastNoted { amount: true },
                restriction: Some(ir::ManaUse::CastSpell(Filter::SameObject(
                    ObjectRef::Earlier {
                        what: ir::EarlierObjects::LastExiled,
                        by: None,
                    }
                ))),
            }
        )
        || !matches!(
            cost.parts.as_slice(),
            [CostPart::TapSymbol, CostPart::RemoveCounters { .. }]
        )
    {
        return None;
    }
    let activation = activation::fixed_activation(cost, limits)?;
    matches!(
        activation.source_counter_cost,
        Some(SourceCounterCostSpec {
            counter: CounterKind::Charge,
            count: 1
        })
    )
    .then(|| crate::compiler_linked_exile_mana::restore(activation))
}
