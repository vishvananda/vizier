//! Sequential optional permanent entries that repeat on an actual arrival.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, single_operation, unannounced};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let [ir::Instruction::Repeatable(round)] = body.instructions.as_slice() else {
        return None;
    };
    let [
        ir::Instruction::ForEachPlayerInTurnOrder {
            players: ir::PlayerSet::All,
            binding,
            starting_with: Some(ir::PlayerRef::AbilityController),
            body,
        },
    ] = round.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::Bound(decider),
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if decider.0 != binding.0 {
        return None;
    }
    let [
        ir::Instruction::Effect {
            result: selection,
            operation: choice,
        },
        ir::Instruction::Effect {
            result: move_result,
            operation: movement,
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (chooses_permanent(choice, binding)
        && moves_selected_permanent(movement, binding, selection)
        && arrived(condition, move_result)
        && otherwise.instructions.is_empty()
        && matches!(single_operation(then), Some(ir::Operation::RepeatProcess)))
    .then(crate::compiler_each_player::each_player_permanent_entry)
}

fn chooses_permanent(operation: &ir::Operation, binding: &ir::LoopBinding) -> bool {
    let ir::Operation::ChooseObjects {
        player: ir::PlayerRef::Bound(player),
        objects:
            ir::ObjectSet::Zone {
                scope:
                    ir::ZoneScope::Players {
                        zone: ir::EventZone::Hand,
                        players: ir::PlayerSet::One(ir::PlayerRef::Bound(hand_owner)),
                    },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::AnyOf(types),
            },
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
        constraints,
    } = operation
    else {
        return false;
    };
    let permanent_types = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    player.0 == binding.0
        && hand_owner.0 == binding.0
        && constraints.is_empty()
        && types.len() == permanent_types.len()
        && permanent_types.iter().all(|kind| {
            types.iter().any(
                |filter| matches!(filter, ir::ObjectFilter::CardType(actual) if std::mem::discriminant(actual) == std::mem::discriminant(kind)),
            )
        })
}

fn moves_selected_permanent(
    operation: &ir::Operation,
    binding: &ir::LoopBinding,
    chosen: &ir::ResultId,
) -> bool {
    matches!(
        operation,
        ir::Operation::Move {
            objects: ir::ObjectSet::Selected(selected),
            destination: ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(ir::PlayerRef::Bound(player)),
                arrival,
            },
            qualifiers,
        } if selected.0 == chosen.0
            && player.0 == binding.0
            && qualifiers.is_empty()
            && !arrival.tapped
            && arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
    )
}

fn arrived(condition: &ir::Condition, movement: &ir::ResultId) -> bool {
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::CountObjects(receipt),
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
        } if matches!(receipt.as_ref(), ir::ObjectSet::TransitionWhere {
            result,
            phase: ir::ObjectPhase::After,
            from: Some(ir::EventZone::Hand),
            to: Some(ir::EventZone::Battlefield),
        } if movement.0 == result.0)
    )
}
