//! Cards that one move puts together on the top or bottom of libraries. Each
//! owner arranges its own cards (rule 401.4): one question for each owner of
//! two or more cards, in APNAP order. A text that names the player who orders
//! the cards asks that player once. All cards then move as one event.
//!
//! The question is the choice by several players that other instructions use,
//! so it can follow and precede other instructions of a program.
//!
//! Work: one pass over the set for the questions and one for the move.

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, ChoosingPlayers, MAXIMUM_BOUNDED_ITEMS, ObjectSetZoneChangeMode, Operation,
    RegionKind, Register, ValueType, register_flow,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::each_player_choice::{holds_joint_choice, select_by_players};
use super::super::operation::apply;
use super::{TYPE, plain_card_arrival};

/// Lower the move of a set of two or more objects to the top or bottom of
/// libraries. `None` leaves every other destination, and the positions and
/// orders that no owner arranges, to the caller.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    destination: &ir::MovementDestination,
    revealed: bool,
) -> Option<Lowered<()>> {
    // Each owner arranges publicly revealed cards when several enter
    // their graveyard at once (rule 404.3).
    if revealed && let ir::MovementDestination::OwnersGraveyard(arrival) = destination {
        return Some(plain_card_arrival(lowering, arrival).and_then(|()| {
            arrange(
                lowering,
                scope,
                set,
                destination,
                ChoosingPlayers::Owners,
                ObjectSetZoneChangeMode::IntoOwnersGraveyards,
            )
        }));
    }
    if let ir::MovementDestination::Library {
        position,
        order,
        arrival,
    } = destination
        && random_bottom(position, order)
    {
        return Some((|| {
            plain_card_arrival(lowering, arrival)?;
            let mode = ObjectSetZoneChangeMode::AtRandomBottomOfOwnersLibraries;
            let mode = scope.emitter.constant(i64::from(mode.tag()));
            scope.emitter.mark_departure(set);
            apply(
                scope,
                ActionKind::ObjectSetZoneChange,
                vec![set, mode],
                MAXIMUM_BOUNDED_ITEMS,
            );
            Ok(())
        })());
    }
    let ir::MovementDestination::Library {
        position,
        order: order @ (ir::MovementOrder::DestinationDefault | ir::MovementOrder::By(_)),
        arrival,
    } = destination
    else {
        return None;
    };
    let mode = match position {
        ir::LibraryPosition::Top => ObjectSetZoneChangeMode::OnTopOfOwnersLibraries,
        ir::LibraryPosition::Bottom => ObjectSetZoneChangeMode::AtBottomOfOwnersLibraries,
        ir::LibraryPosition::BottomRandom
        | ir::LibraryPosition::Shuffled
        | ir::LibraryPosition::FromTop(..)
        | ir::LibraryPosition::TopOrBottom { .. } => return None,
    };
    Some((|| {
        plain_card_arrival(lowering, arrival)?;
        let refuse = |lowering: &mut Lowering, gap| {
            Err(lowering.refuse(TYPE, destination, NodeCapability::Engine(gap)))
        };
        let choosers = match order {
            ir::MovementOrder::By(ir::PlayerRef::AbilityController) => ChoosingPlayers::Arranger,
            ir::MovementOrder::By(_) => {
                return refuse(lowering, "library order that another player chooses");
            }
            ir::MovementOrder::ShuffleExcluding { .. } => {
                return refuse(lowering, "shuffle that leaves out some cards");
            }
            ir::MovementOrder::DestinationDefault | ir::MovementOrder::Random => {
                ChoosingPlayers::Owners
            }
        };
        arrange(lowering, scope, set, destination, choosers, mode)
    })())
}

fn arrange(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    destination: &ir::MovementDestination,
    choosers: ChoosingPlayers,
    mode: ObjectSetZoneChangeMode,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse(TYPE, destination, NodeCapability::Engine(gap)))
    };
    // A wait inside a repeated body has no rebuild.
    if scope.loop_player.is_some()
        || scope.repeated_choice.is_some()
        || scope.coin_process.is_some()
        || scope.life_loss_repeat.is_some()
    {
        return refuse(lowering, "chosen library order inside a loop");
    }
    // A recipient root does not rebuild a choice among library cards that
    // a player looked at or searched for. A mill shows its cards to all.
    if chooses_among_library_cards(scope) {
        return refuse(lowering, "chosen library order after a library read");
    }
    // The record of an earlier choice by several players can hold cards
    // that the next owner does not know, so no root of that owner
    // rebuilds the order. A question of another option of a choice does
    // not precede this one.
    if holds_joint_choice(scope) {
        return refuse(
            lowering,
            "chosen library order after a choice by several players",
        );
    }
    let controller = scope.controller();
    let (ordered, _) = select_by_players(
        scope,
        controller,
        choosers,
        set,
        false,
        (0, MAXIMUM_BOUNDED_ITEMS),
    );
    let mode = scope.emitter.constant(i64::from(mode.tag()));
    scope.emitter.mark_departure(set);
    apply(
        scope,
        ActionKind::ObjectSetZoneChange,
        vec![ordered, mode],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// No player arranges cards that go to the bottom in a random order (rule
/// 401.4). The procedure orders cards that are in exile.
fn random_bottom(position: &ir::LibraryPosition, order: &ir::MovementOrder) -> bool {
    matches!(position, ir::LibraryPosition::BottomRandom)
        || matches!(position, ir::LibraryPosition::Bottom)
            && matches!(order, ir::MovementOrder::Random)
}

/// Whether the body so far shows a player cards of a library and then lets
/// them choose among those cards: a look, a search, or a selection whose
/// candidates come from a library. A card that a zone change put elsewhere is
/// a new object that all rules of its new zone cover, so a mill does not count.
/// The work is linear in the program.
fn chooses_among_library_cards(scope: &Scope) -> bool {
    let mut cards = BTreeSet::new();
    scope
        .emitter
        .effects()
        .any(|operation| shows_library_cards(operation, &mut cards))
}

/// Whether the operation is such a look, search or selection. `cards` holds
/// the registers that name cards of a library.
fn shows_library_cards(operation: &Operation, cards: &mut BTreeSet<u16>) -> bool {
    if let Operation::ResolveRegion {
        out,
        kind: RegionKind::Library,
        ..
    } = operation
    {
        cards.insert(out.index);
        return false;
    }
    if let Operation::ApplyAction { kind, .. } = operation
        && matches!(
            kind,
            ActionKind::InspectLibraryTop
                | ActionKind::SearchRegion
                | ActionKind::BindLibrarySelection
        )
    {
        return true;
    }
    let reads_cards = register_flow::reads(operation)
        .iter()
        .any(|register| cards.contains(&register.index));
    if reads_cards
        && matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection | ActionKind::PlayersObjectSelection,
                ..
            }
        )
    {
        return true;
    }
    if let Operation::ForEach { item, .. } = operation
        && reads_cards
    {
        cards.insert(item.index);
    }
    // The result of a zone change names the new objects, not library cards.
    if reads_cards
        && !matches!(operation, Operation::ProposeEventWithResult { .. })
        && let Some(out) = register_flow::defines(operation)
        && matches!(
            out.value_type,
            ValueType::ObjectSet | ValueType::Object | ValueType::Region
        )
    {
        cards.insert(out.index);
    }
    register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(|inner| shows_library_cards(inner, cards)))
}
