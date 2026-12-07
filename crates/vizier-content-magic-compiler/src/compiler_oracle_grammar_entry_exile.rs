//! A source-entry replacement that exiles up to cast X and reads its receipts.

use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use ir::{
    Condition, Count, EventChange, EventZone, Expr, Instruction, ObjectFilter as Filter,
    ObjectRef::Source, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
    ZoneScope,
};

pub(crate) fn lower(body: &ir::Program) -> Option<super::Lowered> {
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    count: Count::AsManyAsCan(Expr::CastX(Source)),
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ZoneScope::Players {
                                    players: One(AbilityController),
                                    zone: EventZone::Graveyard,
                                },
                            kind: ir::ObjectKind::Card,
                            filter: Filter::CardType(CardType::Creature),
                        },
                    constraints,
                },
            result: chosen,
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selection),
                    destination:
                        ir::MovementDestination::Exile {
                            arrival,
                            visibility: ir::ExileVisibility::FaceUp,
                        },
                    qualifiers,
                },
            result: moved,
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Equal,
                            value: Expr::CastX(Source),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || chosen.0 != selection.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !is_exile(receipt_count(left, moved)?)
        || !matches!(
            super::single_operation(otherwise)?,
            Operation::ModifyEvent {
                change: EventChange::SetDestination(ir::Destination::OwnersGraveyard)
            }
        )
    {
        return None;
    }
    let Operation::ModifyEvent {
        change:
            EventChange::Entry(ir::BattlefieldState::CountersOfChoice {
                kinds,
                amount,
                distinct: false,
            }),
    } = super::single_operation(then)?
    else {
        return None;
    };
    let Filter::AllOf(filters) = receipt_count(amount, moved)? else {
        return None;
    };
    if !matches!(filters.as_slice(), [Filter::CardType(CardType::Creature), arrived] if is_exile(arrived))
        || !matches!(
            kinds.as_slice(),
            [
                CounterKind::PowerToughness(2, 0),
                CounterKind::PowerToughness(1, 1),
                CounterKind::PowerToughness(0, 2),
            ]
        )
    {
        return None;
    }
    Some(crate::compiler_static_replacement::exile_for_entry_counters())
}

fn receipt_count<'a>(expr: &'a Expr, moved: &ir::ResultId) -> Option<&'a Filter> {
    let Expr::CountObjects(objects) = expr else {
        return None;
    };
    let ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    matches!(objects.as_ref(), ObjectSet::Transition {
        result, phase: ir::ObjectPhase::After,
    } if result.0 == moved.0)
    .then_some(filter)
}

fn is_exile(filter: &Filter) -> bool {
    matches!(filter, Filter::InZone(ZoneScope::Shared(EventZone::Exile)))
}
