//! "The top card of your library", "the bottom card of that graveyard", "the
//! top X cards": the members of an ordered zone of one player that are nearest
//! one of its ends, at most as many as the text counts (rules 401.1, 404.1 and
//! 609.3), and the move of those cards between other instructions.
//!
//! A selection names the cards where the program stands. A move of them
//! between other instructions reports its arrivals, so the resolution cursor
//! commits each instruction before the next one reads (rule 608.2c).
//! The work is linear in the count, or in the size of a filtered graveyard.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, Operation, RegionKind, Register, SelectorKind, ValueType, choice_prefix,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{Objects, top_cards};
use super::{library_top, movement, players, values};
use crate::MAXIMUM_BOUNDED_ITEMS;

pub(super) struct Segment<'a> {
    player: &'a ir::PlayerRef,
    zone: RegionKind,
    filter: &'a ir::ObjectFilter,
    count: &'a ir::Expr,
    end: &'a ir::SequenceEnd,
}

/// The cards at one end of one player's library or graveyard.
pub(super) fn segment(objects: &ir::ObjectSet) -> Option<Segment<'_>> {
    let ir::ObjectSet::Take {
        objects,
        count,
        from,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone,
            },
        kind: ir::ObjectKind::Card | ir::ObjectKind::Any,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    let zone = if matches!(zone, ir::EventZone::Library) {
        RegionKind::Library
    } else if matches!(zone, ir::EventZone::Graveyard) {
        RegionKind::Graveyard
    } else {
        return None;
    };
    Some(Segment {
        player,
        zone,
        filter,
        count,
        end: from,
    })
}

/// Whether the resolution visits the players, and `player` is the visited
/// one. Each visit then reads its own library, which no other visit changes,
/// and the moves of all visits are one event (rule 608.2e).
pub(super) fn own_zone_of_a_visit(scope: &Scope, player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::Bound(id)
        if scope.loop_player.is_some_and(|(binding, _)| binding == id.0))
        && scope.repeated_choice.is_none()
        && scope.coin_process.is_none()
        && scope.life_loss_repeat.is_none()
        && super::player_loop::batches_among_effects(scope)
}

/// `None` is another set.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let segment = segment(objects)?;
    Some(
        current(lowering, scope, objects, &segment)
            .and_then(|()| select(lowering, scope, objects, &segment))
            .map(|(cards, maximum, _)| Objects::Set(cards, maximum)),
    )
}

/// The set is read where the program stands, so no earlier instruction of the
/// program may have changed the zone (rule 608.2c).
fn current(
    lowering: &mut Lowering,
    scope: &Scope,
    objects: &ir::ObjectSet,
    segment: &Segment<'_>,
) -> Lowered<()> {
    if own_zone_of_a_visit(scope, segment.player) {
        return Ok(());
    }
    let library = segment.zone == RegionKind::Library;
    let filtered = !matches!(segment.filter, ir::ObjectFilter::Any);
    let current = scope.extent == Extent::Whole
        || scope.emitter.reading_initial_state()
        || library && library_top::libraries_unchanged(scope)
        // The cursor commits each earlier instruction before it reads the
        // library again.
        || library && library_top::reads_committed(scope)
        // The cursor commits an earlier move before the selection from a
        // filtered graveyard.
        || filtered
            && !library
            && scope
                .emitter
                .effects()
                .all(super::exile_record::commits_before_the_read);
    if !current || library && library_top::repeats(scope) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("zone order after an earlier instruction of the program"),
        ));
    }
    Ok(())
}

/// The selection of the segment, its bound and the player whose zone it is.
fn select(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    segment: &Segment<'_>,
) -> Lowered<(Register, u16, Register)> {
    let library = segment.zone == RegionKind::Library;
    let filtered = !matches!(segment.filter, ir::ObjectFilter::Any);
    // A view does not hold the order of the cards below the top of a library.
    if filtered && library {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("search down a library for the cards that a filter describes"),
        ));
    }
    if filtered && matches!(segment.end, ir::SequenceEnd::Bottom) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("bottom cards of a zone that a filter describes"),
        ));
    }
    let printed = if let ir::Expr::Constant(count) = segment.count {
        let count = u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count));
        let Some(count) = count else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("literal top count outside the bounded range"),
            ));
        };
        Some(count)
    } else {
        None
    };
    let maximum = printed.unwrap_or(MAXIMUM_BOUNDED_ITEMS);
    let owner = lowering.field("objects", |lowering| {
        lowering.field("scope", |lowering| {
            lowering.field("players", |lowering| {
                players::lower_player(lowering, scope, segment.player)
            })
        })
    })?;
    let region = movement::resolve_region(scope, segment.zone, Some(owner));
    // A computed number is read once, as the instruction starts (rule
    // 608.2h). Zero and a negative number take no card (rule 107.1b).
    let amount = if let Some(count) = printed {
        scope.emitter.constant(i64::from(count))
    } else {
        lowering.field("count", |lowering| {
            values::nonnegative(lowering, scope, segment.count)
        })?
    };
    let cards = if filtered {
        let test = lowering.field("objects", |lowering| {
            lowering.field("filter", |lowering| {
                super::objects::graveyard_filter(lowering, scope, segment.filter)
            })
        })?;
        let all = super::objects::whole_graveyard(lowering, scope, owner)?;
        let matching =
            super::objects::select_matching(lowering, scope, all, MAXIMUM_BOUNDED_ITEMS, test)?;
        top_of(scope, matching, region, amount, maximum)
    } else {
        match segment.end {
            ir::SequenceEnd::Top => top_cards(scope, region, amount, maximum),
            ir::SequenceEnd::Bottom => bottom_cards(scope, region, amount, maximum),
        }
    };
    Ok((cards, maximum, owner))
}

fn bottom_cards(scope: &mut Scope, region: Register, amount: Register, maximum: u16) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::BottomObjectsInRegion,
        inputs: vec![region, amount],
        maximum,
    });
    cards
}

fn top_of(
    scope: &mut Scope,
    set: Register,
    region: Register,
    amount: Register,
    maximum: u16,
) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::TopObjectsOfSetInRegion,
        inputs: vec![set, region, amount],
        maximum,
    });
    out
}

/// A destination that one result-bearing move can reach.
struct Arrival {
    zone: RegionKind,
    /// A card arrives in its owner's zone, or under its owner's control.
    owners: bool,
    tapped: bool,
}

fn arrival(destination: &ir::MovementDestination) -> Option<Arrival> {
    let card = |zone, owners, arrival: &ir::CardArrival| {
        (arrival.counters.is_empty() && arrival.states.is_empty()).then_some(Arrival {
            zone,
            owners,
            tapped: false,
        })
    };
    match destination {
        // Rule 400.3: a card goes to its owner's hand and graveyard.
        ir::MovementDestination::OwnersHand(state)
        | ir::MovementDestination::Hand { arrival: state, .. } => {
            card(RegionKind::Hand, true, state)
        }
        ir::MovementDestination::OwnersGraveyard(state) => card(RegionKind::Graveyard, true, state),
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Top,
            order: ir::MovementOrder::DestinationDefault,
            arrival: state,
        } => card(RegionKind::Library, true, state),
        ir::MovementDestination::Battlefield {
            controller,
            arrival,
        } if arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            let owners = match controller {
                ir::EntryController::Owner => true,
                ir::EntryController::Player(ir::PlayerRef::AbilityController) => false,
                ir::EntryController::Player(_) => return None,
            };
            Some(Arrival {
                zone: RegionKind::Battlefield,
                owners,
                tapped: arrival.tapped,
            })
        }
        ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => None,
    }
}

/// The move of a segment with other instructions before or after it. `None`
/// leaves a move that is the whole step, and every other destination, to the
/// plain forms. A face-up exile has its own owner, which keeps the arrivals
/// for later instructions.
pub(super) fn committed_move(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let segment = segment(objects)?;
    let arrival = arrival(destination)?;
    if scope.extent == Extent::Whole && library_top::libraries_unchanged(scope)
        || !cursor_commits(scope)
    {
        return None;
    }
    Some(commit(lowering, scope, objects, &segment, &arrival))
}

/// Whether a result-bearing move makes this program run on the resolution
/// cursor, which commits each instruction before the next one reads.
fn cursor_commits(scope: &Scope) -> bool {
    !library_top::repeats(scope)
        && !scope.paying_cost
        // A mana ability resolves at once (rule 605.3b).
        && scope.mana_productions == 0
        && (scope.resolution != Resolution::Other || !scope.owns_program)
        && !scope.emitter.effects().any(choice_prefix::bypasses_cursor)
}

fn commit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    segment: &Segment<'_>,
    arrival: &Arrival,
) -> Lowered<()> {
    let (cards, maximum, owner) = select(lowering, scope, objects, segment)?;
    let zone_owner = matches!(
        arrival.zone,
        RegionKind::Hand | RegionKind::Graveyard | RegionKind::Library
    )
    .then_some(owner);
    let region = movement::resolve_region(scope, arrival.zone, zone_owner);
    let controller = if arrival.owners {
        owner
    } else {
        scope.controller()
    };
    // The move names the owner as the controller of what enters.
    let owners = (arrival.zone == RegionKind::Battlefield && arrival.owners).then(|| {
        let flag = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: flag,
            value: true,
        });
        flag
    });
    let tapped = arrival.tapped.then(|| {
        let flag = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: flag,
            value: true,
        });
        flag
    });
    let Some((mut moves, arrivals)) = scope
        .emitter
        .move_arrivals(cards, region, controller, owners)
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("library move sequence across steps"),
        ));
    };
    if let (Some(tapped), Some(Operation::ProposeEventWithResult { inputs, .. })) =
        (tapped, moves.get_mut(1))
        && let Some(slot) = inputs.get_mut(4)
    {
        *slot = tapped;
    }
    for operation in moves {
        scope.emitter.push(operation);
    }
    super::card_sets::left_by_top_move(scope);
    // No later instruction may take the program off the cursor.
    scope.counts_after_change = true;
    // A card in a public zone stays "that card" (rule 400.7j). A branch does
    // not define the register for the instructions after it.
    if maximum == 1
        && matches!(
            arrival.zone,
            RegionKind::Graveyard | RegionKind::Battlefield
        )
        && scope.emitter.depth() == 0
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope.moved_objects.insert(result, (arrivals, arrival.zone));
    }
    Ok(())
}
