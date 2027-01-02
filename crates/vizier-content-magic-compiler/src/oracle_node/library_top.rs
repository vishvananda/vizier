//! The top card of one library as the object of a move (CR 401.1).
//!
//! The instruction names the card when it runs (CR 608.2h). The program reads
//! the top of the library at the place of the move, after a look or an offer.
//! A look leaves the card where it is (CR 701.20e), so both read one card.
//! A plain read is exact only while no earlier instruction of the program can
//! have changed a library. A move to the owner's hand or graveyard between
//! other instructions reports its arrivals, so the resolution cursor commits
//! each instruction before the next one reads (rule 608.2c). Every other
//! sequence is refused.
//!
//! Work: one selection of at most one card, then one move. The tests visit
//! each emitted instruction once for each move of a top card.

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProposalKind, RegionKind, Register, choice_prefix};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{Objects, select_matching, top_cards};
use super::{card_choice, movement, players};

/// The player whose top library card `objects` names. `None` is another set.
fn top_owner(objects: &ir::ObjectSet) -> Option<&ir::PlayerRef> {
    let ir::ObjectSet::Take {
        objects: pile,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = pile.as_ref()
    else {
        return None;
    };
    Some(player)
}

/// The grammar indexes a single player's library from top to bottom.
pub(super) fn controller_top_query(object: &ir::ObjectRef) -> bool {
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Library,
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    )
}

/// A test of the top card of a library, as in "if a land card is revealed
/// this way" (rule 701.20b). A look or a reveal leaves the card there, so
/// the program reads it at the place of the test. `None` is another set, or a
/// place where a library can have changed.
pub(super) fn matched(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let ir::ObjectSet::Matching {
        objects: top,
        filter,
    } = objects
    else {
        return None;
    };
    let player = top_owner(top)?;
    if repeats(scope) || !libraries_unchanged(scope) {
        return None;
    }
    Some((|| {
        let owner = lowering.field("objects", |lowering| {
            lowering.field("scope", |lowering| {
                lowering.field("players", |lowering| {
                    players::lower_player(lowering, scope, player)
                })
            })
        })?;
        let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
        let one = scope.emitter.constant(1);
        let card = top_cards(scope, library, one, 1);
        let test = lowering.field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })?;
        select_matching(lowering, scope, card, 1, test)
    })())
}

/// Whether the resolution takes turns, where one instruction runs many times.
pub(super) fn repeats(scope: &Scope) -> bool {
    scope.loop_player.is_some()
        || scope.repeated_choice.is_some()
        || scope.coin_process.is_some()
        || scope.life_loss_repeat.is_some()
}

/// A move of the top card to its owner's hand or graveyard with other
/// instructions before or after it (rules 400.3, 608.2c). The move reports its
/// arrivals, so the program runs on the resolution cursor, which commits this
/// move before a later instruction reads. A later read of "that card" keeps
/// what the card was (rule 608.2h). `None` leaves a move that is the whole
/// step, and every other destination, to the plain forms.
pub(super) fn between_steps(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let player = top_owner(objects)?;
    let kind = owners_zone(destination)?;
    if scope.extent != Extent::Step && libraries_unchanged(scope)
        || repeats(scope)
        || scope.paying_cost
        // A mana ability resolves at once (rule 605.3b).
        || scope.mana_productions > 0
        || scope.resolution == Resolution::Other && scope.owns_program
        || scope.emitter.effects().any(choice_prefix::bypasses_cursor)
    {
        return None;
    }
    Some(commit_top(lowering, scope, objects, player, kind))
}

fn commit_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    player: &ir::PlayerRef,
    kind: RegionKind,
) -> Lowered<()> {
    let owner = lowering.field("objects", |lowering| {
        lowering.field("scope", |lowering| {
            lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, player)
            })
        })
    })?;
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let one = scope.emitter.constant(1);
    let card = top_cards(scope, library, one, 1);
    let region = movement::resolve_region(scope, kind, Some(owner));
    let (moves, arrivals) = scope
        .emitter
        .move_arrivals(card, region, owner, None)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("library move sequence across steps"),
            )
        })?;
    if libraries_unchanged(scope) {
        super::card_sets::mark_public_top_departure(scope, owner);
    }
    for operation in moves {
        scope.emitter.push(operation);
    }
    super::card_sets::left_by_top_move(scope);
    // No later instruction may take the program off the cursor.
    scope.counts_after_change = true;
    // A card in a public zone stays "that card" (rule 400.7j). A branch does
    // not define the register for the instructions after it.
    if kind == RegionKind::Graveyard
        && scope.emitter.depth() == 0
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope.moved_objects.insert(result, (arrivals, kind));
    }
    Ok(())
}

/// The zone of the card's owner that takes the card as it is.
fn owners_zone(destination: &ir::MovementDestination) -> Option<RegionKind> {
    let (kind, arrival) = match destination {
        ir::MovementDestination::OwnersHand(arrival)
        | ir::MovementDestination::Hand { arrival, .. } => (RegionKind::Hand, arrival),
        ir::MovementDestination::OwnersGraveyard(arrival) => (RegionKind::Graveyard, arrival),
        ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => return None,
    };
    (arrival.counters.is_empty() && arrival.states.is_empty()).then_some(kind)
}

/// Whether an earlier instruction offers a card to be played.
fn offered(scope: &Scope) -> bool {
    scope.emitter.effects().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::OfferPlays,
                ..
            }
        )
    })
}

/// The top card that a move to `destination` names. `None` leaves every other
/// object set and destination to the general owners. An empty library gives an
/// empty set, and the move then does nothing (CR 609.3).
pub(super) fn moved(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<Objects>> {
    let player = top_owner(objects)?;
    if !receives(destination) {
        return None;
    }
    // A later step of a sequence, or one after a change of a library, needs
    // the committed order of the library. After an offer the card of "it"
    // can be gone, so the top card can be another one.
    if (scope.extent == Extent::Step || !libraries_unchanged(scope))
        && (!reads_committed(scope) || offered(scope))
        || repeats(scope)
    {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("library move sequence across steps"),
        )));
    }
    Some((|| {
        let owner = lowering.field("objects", |lowering| {
            lowering.field("scope", |lowering| {
                lowering.field("players", |lowering| {
                    players::lower_player(lowering, scope, player)
                })
            })
        })?;
        let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
        let one = scope.emitter.constant(1);
        Ok(Objects::Set(top_cards(scope, library, one, 1), 1))
    })())
}

/// The destinations that take one card with no question and no new state. A
/// battlefield arrival, a face-down exile and the other library positions keep
/// their refusals.
fn receives(destination: &ir::MovementDestination) -> bool {
    match destination {
        ir::MovementDestination::OwnersHand(..)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(..) => true,
        ir::MovementDestination::Library { position, .. } => match position {
            ir::LibraryPosition::Top | ir::LibraryPosition::Bottom => true,
            ir::LibraryPosition::Shuffled
            | ir::LibraryPosition::FromTop(..)
            | ir::LibraryPosition::BottomRandom
            | ir::LibraryPosition::TopOrBottom { .. } => false,
        },
        ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => false,
    }
}

/// Whether every effect so far leaves every library as it was.
pub(super) fn libraries_unchanged(scope: &Scope) -> bool {
    scope.emitter.effects().all(keeps_libraries)
}

/// Whether the engine reads a library here as the earlier instructions left
/// it: the cursor commits them, and each one that can change a library is one
/// that makes the program walk.
pub(super) fn reads_committed(scope: &Scope) -> bool {
    super::scan::order_committed(scope, false) && scope.emitter.effects().all(seen_by_walk)
}

fn seen_by_walk(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(seen_by_walk);
    }
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().all(seen_by_walk);
    }
    // A counter moves a card of the stack. A selection and its record move
    // nothing.
    keeps_libraries(operation)
        || choice_prefix::changes_library(operation)
        || matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject
                    | ActionKind::BindLibrarySelection
                    | ActionKind::ObjectSelection,
                ..
            }
        )
}

/// Whether every effect so far leaves the top card of every library where it
/// is, where the effects also make players lose life. A gain of life is not
/// one of them: an effect can replace it with draws.
pub(super) fn tops_unmoved(scope: &Scope) -> bool {
    let mut losses = BTreeSet::new();
    scope
        .emitter
        .effects()
        .all(|operation| keeps_tops(operation, &mut losses))
}

/// `losses` holds the registers of amounts that are not above zero. The life
/// change of a loss proposes one of them.
fn keeps_tops(operation: &Operation, losses: &mut BTreeSet<u16>) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(|one| keeps_tops(one, losses));
    }
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().all(|one| keeps_tops(one, losses));
    }
    if let Operation::CheckedNegate { out, .. } = operation {
        losses.insert(out.index);
    } else if let Operation::ConstInt { out, value } = operation
        && *value <= 0
    {
        losses.insert(out.index);
    }
    if let Operation::ProposeEvent {
        kind: ProposalKind::LifeChange,
        inputs,
    } = operation
    {
        return matches!(inputs.as_slice(), [_, amount] if losses.contains(&amount.index));
    }
    keeps_libraries(operation)
}

/// Whether the instruction leaves every library as it was: a read, a decision,
/// a look or a reveal, or a block of these.
fn keeps_libraries(operation: &Operation) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(keeps_libraries);
    }
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations.iter().all(keeps_libraries);
    }
    choice_prefix::read_only(operation)
        || matches!(
            operation,
            Operation::Choose { .. }
                | Operation::PayCost { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    ..
                }
                | Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    continuation_slot: None,
                    ..
                }
                // A ballot moves no card.
                | Operation::ApplyAction {
                    kind: ActionKind::ConductVote,
                    ..
                }
        )
}
