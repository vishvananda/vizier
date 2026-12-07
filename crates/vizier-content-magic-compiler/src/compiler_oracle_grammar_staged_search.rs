//! Lower a private search funded by a sacrifice and a possible mana-value difference.

use oracle_ir_grammar::model::{
    ir::{
        Announcement, BattlefieldArrival, CardArrival, Comparison, Condition, CostObjectView,
        CostPart, Count, EarlierObjects, EntryController, EventZone, Expr, Information,
        Instruction, ManaSymbol, MovementDestination, NumberTest, ObjectFilter, ObjectKind,
        ObjectMeasure, ObjectPhase, ObjectRef, ObjectSet, Operation, PaymentRef, PlayerRef,
        PlayerSet, Program, Property, ResultId, SearchChoice, ZoneScope,
    },
    mtg_types::CardType,
};

use crate::{
    ZoneMoveDestination, ZoneMovePlacement,
    compiler_ordered_zones::staged_filtered_region_choice_dynamic_payment,
};

use super::super::{target_move::permanent_type, unannounced};
use super::Lowered;

pub(super) fn lower(announcement: &Announcement, body: &Program) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            result: sacrifice,
            operation:
                Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: false,
                },
        },
        Instruction::If {
            condition: Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if sacrifice.0 != paid.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    let [
        CostPart::Sacrifice {
            choose: Some(Count::Exactly(Expr::Constant(1))),
            objects:
                ObjectSet::Zone {
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter: ObjectFilter::CardType(sacrificed_type),
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let searched_type = search_and_move(then, sacrifice)?;
    let kind = permanent_type(sacrificed_type)?;
    if permanent_type(searched_type)? != kind {
        return None;
    }
    Some((
        staged_filtered_region_choice_dynamic_payment(
            kind,
            kind,
            ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Graveyard,
                placement: ZoneMovePlacement::Top,
            },
        ),
        "spell.staged_filtered_region_choice_dynamic_payment",
        "zone.staged_filtered_region_choice_dynamic_payment",
    ))
}

fn search_and_move<'a>(body: &'a Program, sacrifice: &ResultId) -> Option<&'a CardType> {
    let [
        Instruction::Effect {
            result: found,
            operation:
                Operation::Search {
                    searcher: PlayerRef::AbilityController,
                    library_owner: PlayerRef::AbilityController,
                    top: None,
                    choices,
                    also,
                    either: false,
                    outside: false,
                },
        },
        Instruction::If {
            condition,
            then,
            otherwise,
        },
        Instruction::Effect {
            operation:
                Operation::Shuffle {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    excluding: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        SearchChoice {
            filter: ObjectFilter::CardType(card_type),
            count: Count::UpTo(Expr::Constant(1)),
            constraints,
        },
    ] = choices.as_slice()
    else {
        return None;
    };
    (found.0 != sacrifice.0
        && also.is_empty()
        && constraints.is_empty()
        && otherwise.instructions.is_empty()
        && matches!(nonempty(condition)?, ObjectSet::Selected(result) if result.0 == found.0)
        && move_by_difference(then, sacrifice, found))
    .then_some(card_type)
}

fn nonempty(condition: &Condition) -> Option<&ObjectSet> {
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::Greater,
                value: Expr::Constant(0),
            },
    } = condition
    else {
        return None;
    };
    Some(objects)
}

fn move_by_difference(body: &Program, sacrifice: &ResultId, found: &ResultId) -> bool {
    let [
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Some(ObjectSet::Matching {
        objects,
        filter:
            ObjectFilter::Property {
                property: Property::ManaValue,
                test:
                    NumberTest::Compare {
                        comparison: Comparison::LessOrEqual,
                        value,
                    },
            },
    }) = nonempty(condition)
    else {
        return false;
    };
    matches!(objects.as_ref(), ObjectSet::Selected(result) if result.0 == found.0)
        && sacrificed_mana_value(value, sacrifice)
        && move_selected(then, found, true)
        && optional_difference(otherwise, sacrifice, found)
}

fn optional_difference(body: &Program, sacrifice: &ResultId, found: &ResultId) -> bool {
    let [
        Instruction::Effect {
            result: payment,
            operation:
                Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        Instruction::If {
            condition: Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [
        CostPart::ManaWithX {
            mana,
            x: Some(Expr::Subtract(left, right)),
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    // The guarded prefix has exactly one search, so an implicit Found binds to it.
    matches!(mana.as_slice(), [ManaSymbol::X])
        && matches!(left.as_ref(), Expr::Earlier {
            what: EarlierObjects::Found, measure: ObjectMeasure::Of(Property::ManaValue),
            result, filter: None, by: None,
        } if result.as_ref().is_none_or(|result| result.0 == found.0))
        && sacrificed_mana_value(right, sacrifice)
        && payment.0 != sacrifice.0
        && payment.0 != found.0
        && paid.0 == payment.0
        && move_selected(then, found, true)
        && move_selected(otherwise, found, false)
}

fn sacrificed_mana_value(expr: &Expr, sacrifice: &ResultId) -> bool {
    let Expr::ObjectProperty {
        object: ObjectRef::Query { objects, index: 0 },
        property: Property::ManaValue,
        information: Information::CurrentOrLastKnown,
    } = expr
    else {
        return false;
    };
    matches!(objects.as_ref(), ObjectSet::CostObjects {
        payment: PaymentRef::Resolution(result), component,
        view: CostObjectView::Inputs, phase: ObjectPhase::Before,
    } if result.0 == sacrifice.0 && component.as_slice() == [0])
}

fn move_selected(body: &Program, found: &ResultId, enter: bool) -> bool {
    let [
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(result),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    result.0 == found.0
        && qualifiers.is_empty()
        && match (enter, destination) {
            (
                true,
                MovementDestination::Battlefield {
                    controller: EntryController::Player(PlayerRef::AbilityController),
                    arrival:
                        BattlefieldArrival {
                            controller: None,
                            tapped: false,
                            counters,
                            states,
                        },
                },
            ) => counters.is_empty() && states.is_empty(),
            (false, MovementDestination::OwnersGraveyard(CardArrival { counters, states })) => {
                counters.is_empty() && states.is_empty()
            }
            _ => false,
        }
}
