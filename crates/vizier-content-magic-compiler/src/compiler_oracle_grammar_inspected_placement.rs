//! Lower a private look followed by an offer to move the inspected top card.

use oracle_ir_grammar::model::ir::{
    CardArrival, Condition, CostPart, EntryController, Instruction, LibraryPosition,
    MovementDestination, MovementOrder, ObjectFilter, Operation, PlayerRef, PlayerSet, Program,
};
use vizier_content_magic::inspected_top_placement::Fallback;

use super::controller_top_count;
use crate::LibraryTopAction;

pub(super) fn lower(remaining: &[Instruction]) -> Option<LibraryTopAction> {
    if let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = remaining
    {
        return placement(body, Fallback::Keep);
    }
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
            result: payment,
        },
        Instruction::If {
            condition: Condition::Not(condition),
            then,
            otherwise,
        },
    ] = remaining
    else {
        return None;
    };
    if !matches!(condition.as_ref(), Condition::PaymentChosen(result) if result.0 == payment.0)
        || !otherwise.instructions.is_empty()
        || !optional_bottom(then)
    {
        return None;
    }
    let [
        CostPart::PlayerAction {
            player: PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    placement(body, Fallback::MayBottom)
}

fn placement(body: &Program, fallback: Fallback) -> Option<LibraryTopAction> {
    let [
        Instruction::Effect {
            operation:
                Operation::MoveTopCard {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    cards: ObjectFilter::CardType(card_type),
                    destination:
                        MovementDestination::Battlefield {
                            controller: EntryController::Owner,
                            arrival,
                        },
                    reveal: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if arrival.controller.is_some() || !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    Some(LibraryTopAction::ChooseInspectedPlacement {
        card_type: super::super::target_move::permanent_type(card_type)?,
        tapped: arrival.tapped,
        fallback,
    })
}

fn optional_bottom(program: &Program) -> bool {
    let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    matches!(&body.instructions[..],
        [Instruction::Effect {
            operation: Operation::Move {
                objects,
                destination: MovementDestination::Library {
                    position: LibraryPosition::Bottom,
                    order: MovementOrder::DestinationDefault,
                    arrival: CardArrival { counters, states },
                },
                qualifiers,
            },
            ..
        }] if controller_top_count(objects) == Some(1) && qualifiers.is_empty()
            && states.is_empty() && counters.is_empty()
    )
}
