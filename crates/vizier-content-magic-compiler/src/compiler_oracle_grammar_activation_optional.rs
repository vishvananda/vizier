//! Optional resolution effects with the ability controller as the decider.

use oracle_ir_grammar::model::{ir, mtg_types::SuperType};

use crate::compiler_activated::hand::{HandCardType, optional_hand_permanent};

use super::super::super::{
    Lowered, mechanics, search, single_operation, single_target, target_domain, target_move,
    unannounced,
};
use super::fixed_activation;
use ir::{ObjectRef, PlayerRef::AbilityController, PlayerSet::One};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let activation = fixed_activation(cost, limits)?;
    if unannounced(announcement) {
        let (card_type, subtype) = hand_card_choice(body)?;
        return Some(optional_hand_permanent(
            activation,
            Vec::new(),
            card_type,
            subtype,
        ));
    }
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(
        single_operation(body)?,
        ir::Operation::Keyword {
            actor: One(AbilityController),
            action: ir::KeywordAction::TapOrUntap {
                object: ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                },
            },
        }
    ) {
        return None;
    }
    let ir::ObjectFilter::AnyOf(_) = &target.filter else {
        return None;
    };
    let types = target_move::permanent_type_alternatives(&target.filter)?;
    Some(crate::compiler_activated::composed::tap_state_choice(
        activation,
        crate::TargetSpecPredicate::PermanentTypes(types),
    ))
}

fn hand_card_choice(body: &ir::Program) -> Option<(HandCardType, &'static str)> {
    use ir::ObjectFilter as Filter;

    let Filter::AllOf(filters) = hand_to_battlefield(body)? else {
        return None;
    };
    let ([Filter::Subtype(subtype), card_type] | [card_type, Filter::Subtype(subtype)]) =
        filters.as_slice()
    else {
        return None;
    };
    match card_type {
        Filter::Supertype(SuperType::Basic) => Some((
            HandCardType::BasicLand,
            mechanics::basic_land_label(subtype)?,
        )),
        Filter::AnyOf(types) if search::all_permanent_types(types) => Some((
            HandCardType::Permanent,
            target_move::permanent_subtype_label(subtype)?,
        )),
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar::lowering) fn hand_to_battlefield(
    body: &ir::Program,
) -> Option<&ir::ObjectFilter> {
    use ir::{
        Count, EventZone, Expr, Instruction::Effect, ObjectKind, ObjectSet, Operation, ZoneScope,
    };
    let [
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            scope:
                                ZoneScope::Players {
                                    zone: EventZone::Hand,
                                    players: One(AbilityController),
                                },
                            filter,
                        },
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
            result: choice,
        },
        Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Player(AbilityController),
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if choice.0 != selected.0
        || !constraints.is_empty()
        || !qualifiers.is_empty()
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(filter)
}
