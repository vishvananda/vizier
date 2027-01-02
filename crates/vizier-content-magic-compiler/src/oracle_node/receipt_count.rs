//! "That many" and "for each card discarded this way": the objects that one
//! earlier instruction of this resolution did move, destroy, sacrifice,
//! discard or tap (rules 608.2c and 608.2h). A replaced or impossible action
//! does not count; the engine reports what it performed.
//!
//! The first read binds the receipt of that instruction at the place of the
//! instruction, so each later read, also in a branch, sees the same value.
//! Only an instruction of the program itself is read, not one in a branch or
//! in a loop for each player. The count is one value for all its players.
//!
//! Work: one binding for each counted instruction, which reads the earlier
//! operations once, and one pass over the objects for each filtered read. No
//! read scans a zone or the history.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, Operation,
    ProposalKind, QueryKind, RegionKind, Register, SelectorKind, TALLIED_PLAYERS_CAPTURE,
    ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{choose_domain, move_results, objects, players};
use super::{Did, changes_tap, destination};

/// What a bound receipt tells a count.
#[derive(Debug, Clone, Copy)]
pub(in crate::oracle_node) struct Counted {
    number: Register,
    /// The objects, for a count with a filter.
    members: Option<Members>,
}

#[derive(Debug, Clone, Copy)]
enum Members {
    /// The objects as they last existed (rule 608.2h).
    LastKnown(Register),
    /// The discarded cards that are in a public zone (rule 701.9c).
    Cards(Register),
}

/// Why a test of a destroyed permanent is not read. Oracle IR gives the
/// controller test of "that permanent", destroyed or not, the reference of
/// "destroyed this way".
fn unread_destroyed_test(filter: &ir::ObjectFilter) -> Option<&'static str> {
    fn controller_only(filter: &ir::ObjectFilter) -> bool {
        if let ir::ObjectFilter::AllOf(parts) = filter {
            parts.iter().all(controller_only)
        } else {
            matches!(filter, ir::ObjectFilter::ControlledBy(_))
        }
    }
    controller_only(filter)
        .then_some("a controller test that is not told apart from a test of the target")
}

/// The set that holds this one object. The reads that make it go to `reads`.
fn as_set(scope: &mut Scope, object: Register, reads: &mut Vec<Operation>) -> Option<Register> {
    if object.value_type == ValueType::ObjectSet {
        return Some(object);
    }
    let object = if object.value_type == ValueType::Target {
        let held = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        reads.push(Operation::Query {
            out: held,
            kind: QueryKind::TargetObject,
            inputs: vec![object],
        });
        held
    } else if object.value_type == ValueType::Object {
        object
    } else {
        return None;
    };
    let set = scope.emitter.register(ValueType::ObjectSet);
    reads.push(Operation::AsObjectSet {
        out: set,
        input: object,
    });
    Some(set)
}

/// The permanents that the destruction of `result` destroyed, as they last
/// existed (rules 608.2h and 701.8b). `None` is another instruction.
fn destroyed_set(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some(set) = scope.destroyed.filter(|set| set.result == result) {
        return Some(set.objects);
    }
    if !matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Destroy)
    ) {
        return None;
    }
    let (Members::LastKnown(set) | Members::Cards(set)) = bound(scope, result)?.members?;
    Some(set)
}

/// The permanents or cards that the instruction of `result` put into a
/// graveyard, as they last existed (rules 608.2h and 700.4). A replacement can
/// send a destroyed permanent elsewhere (rule 701.8). `None` is an instruction
/// that is no destruction or move.
pub(in crate::oracle_node) fn graveyard_departed(
    scope: &mut Scope,
    result: u32,
) -> Option<Register> {
    let moved = matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Move { .. })
    );
    if !(moved || destroys(scope, result)) {
        return None;
    }
    if let Some(made) = ended_destruction(scope, result) {
        let (reads, proposal, _) = destruction(scope, &made)?;
        if !scope.emitter.replace_in_branch(&made, reads) {
            return None;
        }
        let Operation::ProposeEventWithResult { out, .. } = proposal else {
            return None;
        };
        scope.receipts.get_mut(&result)?.made = proposal;
        return scope.emitter.graveyard_departures(out);
    }
    let set = departed(scope, result)?;
    scope.emitter.graveyard_departures(set)
}

/// A destruction in a branch that has ended, such as one that a player was
/// offered. Its results are read after the branch.
fn ended_destruction(scope: &Scope, result: u32) -> Option<Operation> {
    let receipt = scope.receipts.get(&result)?;
    (matches!(receipt.did, Did::Destroy)
        && !scope.emitter.in_program(&receipt.made)
        && !scope.emitter.current_block().contains(&receipt.made))
    .then(|| receipt.made.clone())
}

/// "Put into a graveyard this way", named as the objects were before the
/// move. A count with no filter can also name what arrived, or the set in the
/// graveyard: it has the same number of members. `None` is another set.
pub(in crate::oracle_node) fn graveyard_set(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    plain_count: bool,
) -> Option<Register> {
    let result = if let ir::ObjectSet::TransitionWhere {
        result,
        phase,
        from: Some(ir::EventZone::Battlefield | ir::EventZone::Library) | None,
        to: Some(ir::EventZone::Graveyard),
    } = objects
    {
        (matches!(phase, ir::ObjectPhase::Before) || plain_count && destroys(scope, result.0))
            .then_some(result.0)
    } else if let ir::ObjectSet::InZone {
        objects: inner,
        zone: ir::EventZone::Graveyard,
    } = objects
        && let ir::ObjectSet::Transition { result, .. } = inner.as_ref()
    {
        (plain_count && destroys(scope, result.0)).then_some(result.0)
    } else {
        None
    };
    graveyard_departed(scope, result?)
}

/// "Those creatures" after a tap or an untap of them: the same permanents,
/// which the change does not replace with other objects. `None` is a result of
/// another instruction.
pub(in crate::oracle_node) fn tapped_set(scope: &mut Scope, result: u32) -> Option<Register> {
    matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Tap { .. })
    )
    .then(|| departed(scope, result))?
}

/// "Choose up to that many creatures tapped this way": the permanents that
/// the tap or untap of `result` turned, without those that were tapped or
/// untapped before it.
pub(in crate::oracle_node) fn turned_set(scope: &mut Scope, result: u32) -> Option<Register> {
    let receipt = scope.receipts.get(&result)?;
    let Did::Tap { tapped, .. } = receipt.did else {
        return None;
    };
    let made = receipt.made.clone();
    if !scope.emitter.current_block().contains(&made) && !scope.emitter.in_program(&made) {
        return None;
    }
    let (reads, turned) = super::turned_by_tap(scope, &made, tapped)?;
    scope.emitter.insert_before(&made, reads).then_some(turned)
}

/// Whether the instruction of `result` is a destruction.
fn destroys(scope: &Scope, result: u32) -> bool {
    matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Destroy)
    ) || scope.destroyed.is_some_and(|set| set.result == result)
}

/// The objects that the instruction of `result` acted on, where "those
/// permanents" or "the cards moved this way" names them (rules 400.7, 608.2c
/// and 608.2h). A move, destruction, sacrifice or discard holds what it did
/// take, as it last was. A tap holds every permanent that it named. `None` is
/// an instruction with no such record.
pub(in crate::oracle_node) fn departed(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some(set) = sacrificed_one(scope, result).or_else(|| destroyed_set(scope, result)) {
        return Some(set);
    }
    let receipt = scope.receipts.get(&result)?.clone();
    if !scope.emitter.current_block().contains(&receipt.made)
        && !scope.emitter.in_program(&receipt.made)
    {
        return None;
    }
    match receipt.did {
        Did::Move { .. } => {
            let (proposal, _) = scope.emitter.made_move(&receipt.made)?;
            let Operation::ProposeEventWithResult { out, .. } = proposal else {
                return None;
            };
            scope.receipts.get_mut(&result)?.made = proposal;
            Some(out)
        }
        Did::Tap { .. } => {
            let (Operation::ProposeEvent { inputs, .. } | Operation::ApplyAction { inputs, .. }) =
                &receipt.made
            else {
                return None;
            };
            let [named, _] = inputs.as_slice() else {
                return None;
            };
            let mut reads = Vec::new();
            let set = as_set(scope, *named, &mut reads)?;
            (reads.is_empty() || scope.emitter.insert_before(&receipt.made, reads)).then_some(set)
        }
        Did::Sacrifice { .. } => {
            let (Members::LastKnown(set) | Members::Cards(set)) =
                sacrificed_members(scope, result)?;
            Some(set)
        }
        Did::Discard { .. } => {
            let (Members::LastKnown(set) | Members::Cards(set)) = bound(scope, result)?.members?;
            Some(set)
        }
        Did::Always
        | Did::Counters { .. }
        | Did::Transform
        | Did::Attach
        | Did::Damage
        | Did::Destroy => None,
    }
}

/// "That creature" as it was before the instruction took it (rule 608.2h):
/// the permanent that a sacrifice of one took, or the object that a move or a
/// destruction of one object took, as it last was. `None` is another
/// instruction.
pub(in crate::oracle_node) fn before_one(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some(set) = sacrificed_one(scope, result) {
        return Some(set);
    }
    if !scope.receipts.get(&result)?.before_one {
        return None;
    }
    departed(scope, result)
}

/// The count of "the objects of that instruction", with or without a filter.
/// `None` is another object set, or a result with no receipt to count.
pub(in crate::oracle_node) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    if let Some(count) = super::super::stack_sweep::countered(scope, set) {
        return Some(Ok(count));
    }
    if let Some(count) = super::super::ability_source::count(lowering, scope, set) {
        return Some(count);
    }
    if let Some((cards, filter)) = revealed_to_hand(scope, set) {
        return Some(filtered(
            lowering,
            scope,
            Some(Members::LastKnown(cards)),
            filter,
        ));
    }
    let named = receipt_set(scope, set)?;
    if let Some(zone) = named.zone {
        return count_reached(lowering, scope, &named, zone);
    }
    let Some(counted) = bound(scope, named.result) else {
        return count_departed(lowering, scope, &named);
    };
    if let Some(player) = named.player {
        return share(lowering, scope, &named, counted, (set, player));
    }
    let Some(filter) = named.filter.as_ref() else {
        return Some(Ok(counted.number));
    };
    // A batch of sacrifices is counted first and names its members on request.
    let members = counted
        .members
        .or_else(|| sacrificed_members(scope, named.result))
        .or_else(|| {
            super::super::performed::departed(scope, named.result, None).map(Members::LastKnown)
        });
    Some(filtered(lowering, scope, members, filter))
}

/// Keep how many objects each of these players moved by the loop of `result`.
///
/// The numbers are public. A card that leaves a hand for a library is not: the
/// other players do not know it, so a resolution that waits later holds the
/// number and not the card (rules 400.7, 401.2 and 608.2h). A permanent that a
/// replacement sent elsewhere moved too (ruling on Warp World). Of the cards
/// that a player shuffled into a library, only those count that reached it
/// (ruling on Winds of Change).
///
/// Work: one pass over the moved objects for each player.
pub(in crate::oracle_node) fn keep_moved(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    result: u32,
) -> Lowered<()> {
    if !scope.own_card_moves.contains(&result)
        || scope.emitter.declares_capture(TALLIED_PLAYERS_CAPTURE)
    {
        return Ok(());
    }
    let moved = if scope.cards_to_library.contains(&result) {
        super::super::performed::sent(scope, result, RegionKind::Library)
    } else {
        super::super::performed::departed(scope, result, None)
    };
    let Some(moved) = moved else {
        return Ok(());
    };
    scope.emitter.capture(CaptureSpec {
        tag: TALLIED_PLAYERS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::PlayerSet,
    });
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    players::each_player(
        scope,
        visited,
        players::Timing::TurnOrder,
        |scope, player| {
            let own = owned(scope, moved, player);
            let number = scope.emitter.register(ValueType::Int);
            scope.emitter.push(size(number, own));
            let copies = scope.emitter.register(ValueType::PlayerSet);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: copies,
                kind: QueryKind::PlayerCopies,
                inputs: vec![player, number],
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: TALLIED_PLAYERS_CAPTURE,
                value: copies,
            });
        },
    );
    scope.moved_tally = Some(result);
    Ok(())
}

/// The members that the player owns.
fn owned(scope: &mut Scope, objects: Register, player: Register) -> Register {
    let own = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: own,
        selector: SelectorKind::ObjectsInSetOwnedByPlayer,
        inputs: vec![objects, player],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    own
}

/// "That many" after a move to any zone: the objects that left their zones by
/// it, as they last existed. One player's share is what the loop kept for that
/// player, or the public objects of the move that the player owns. `None` is an
/// instruction without that record.
///
/// Work: one pass over the moved objects.
fn count_departed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    named: &Named<'_>,
) -> Option<Lowered<Register>> {
    if let Some(player) = named.player
        && named.filter.is_none()
        && scope.moved_tally == Some(named.result)
    {
        return Some((|| {
            let player = players::lower_player(lowering, scope, player)?;
            let kept = super::load(scope, TALLIED_PLAYERS_CAPTURE, ValueType::PlayerSet);
            let number = scope.emitter.register(ValueType::Int);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out: number,
                kind: QueryKind::PlayerCount,
                inputs: vec![player, kept],
            });
            Ok(number)
        })());
    }
    // No later wait can hold the cards that a library hides.
    if scope.cards_to_library.contains(&named.result)
        || named.player.is_some() && !scope.own_card_moves.contains(&named.result)
    {
        return None;
    }
    let all = super::super::performed::departed(scope, named.result, None)?;
    Some((|| {
        let own = if let Some(player) = named.player {
            let player = players::lower_player(lowering, scope, player)?;
            owned(scope, all, player)
        } else {
            all
        };
        let own = if let Some(filter) = named.filter.as_ref() {
            matched(lowering, scope, Members::LastKnown(own), filter)?
        } else {
            own
        };
        let number = scope.emitter.register(ValueType::Int);
        scope.emitter.push(size(number, own));
        Ok(number)
    })())
}

/// A choice from a revealed set can split that set across several moves.
/// The choice register proves which cards were public, but only the move's
/// receipt says which of them actually reached a hand (rules 400.7, 614.6).
/// Keep this a count operand: it grants no access to a hidden successor.
fn revealed_to_hand<'a>(
    scope: &mut Scope,
    set: &'a ir::ObjectSet,
) -> Option<(Register, &'a ir::ObjectFilter)> {
    let ir::ObjectSet::Matching { objects, filter } = set else {
        return None;
    };
    // A singleton union still names exactly one producer. Never discard
    // the other members of a larger union.
    let source = if let ir::ObjectSet::Union(parts) = objects.as_ref() {
        let [one] = parts.as_slice() else {
            return None;
        };
        one
    } else {
        objects.as_ref()
    };
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = source
    else {
        return None;
    };
    let id = result.0;
    if !scope.hand_results.contains(&id) || scope.outer_moves.contains(&id) {
        return None;
    }
    let selected = scope.hidden_moves.get(&id)?;
    if !scope.selections.iter().any(|(&choice, (cards, bound))| {
        *bound == 1 && cards == selected && super::super::card_sets::shown(scope, choice)
    }) {
        return None;
    }
    let cards = super::super::performed::sent(scope, id, RegionKind::Hand)?;
    Some((cards, filter))
}

/// "Cards exiled this way", "if it is put into a graveyard this way": the
/// objects of the instruction that reached the zone that the text names
/// (rules 400.7 and 608.2c). A filter reads them as they last existed (rule
/// 608.2h). `None` is an instruction with no record of that zone.
fn count_reached(
    lowering: &mut Lowering,
    scope: &mut Scope,
    named: &Named<'_>,
    zone: RegionKind,
) -> Option<Lowered<Register>> {
    let Some(filter) = named.filter.as_ref() else {
        // A move counts its arrivals in the zone as it completes.
        if zone != RegionKind::Graveyard && destination(scope, named.result) == Some(zone) {
            return Some(Ok(bound(scope, named.result)?.number));
        }
        let set = reached_set(scope, named.result, zone)?;
        let number = scope.emitter.register(ValueType::Int);
        scope.emitter.push(size(number, set));
        return Some(Ok(number));
    };
    let set = reached_set(scope, named.result, zone)?;
    // The node of "creature card" is the node of the type alone, and a token
    // is no card (rule 111.6). Only a move of cards is counted by a filter.
    if zone == RegionKind::Exile && describes_only(filter) && !moves_only_cards(scope, named.result)
    {
        return Some(Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("number of the cards among exiled permanents"),
        )));
    }
    Some(filtered(
        lowering,
        scope,
        Some(Members::LastKnown(set)),
        filter,
    ))
}

/// Whether the filter says only what an object is, as "creature card" reads.
/// A filter that names a controller or leaves out tokens reads permanents.
fn describes_only(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) | ir::ObjectFilter::AnyOf(parts) = filter {
        return parts.iter().all(describes_only);
    }
    // No permanent is an instant or a sorcery, so those count only cards.
    if let ir::ObjectFilter::CardType(card_type) = filter {
        return !matches!(card_type, CardType::Instant | CardType::Sorcery);
    }
    matches!(
        filter,
        ir::ObjectFilter::Supertype(..)
            | ir::ObjectFilter::Subtype(..)
            | ir::ObjectFilter::Color(..)
            | ir::ObjectFilter::Colorless
    )
}

/// Whether the move of `result` can take no permanent.
fn moves_only_cards(scope: &Scope, result: u32) -> bool {
    matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Move { cards: true, .. })
    )
}

/// The objects that the instruction of `result` took to `zone`, as they last
/// existed. No card replaces its own arrival in exile.
fn reached_set(scope: &mut Scope, result: u32, zone: RegionKind) -> Option<Register> {
    if zone == RegionKind::Graveyard {
        return graveyard_departed(scope, result);
    }
    (zone == RegionKind::Exile && destination(scope, result) == Some(zone))
        .then(|| departed(scope, result))?
}

/// The number of one player's share of the instruction: the permanents that
/// they controlled as they were sacrificed, or the matching cards that they
/// own that a discard put in a public zone (rules 608.2h, 701.9c and
/// 701.21a). `None` is an instruction whose objects are not recorded.
fn share(
    lowering: &mut Lowering,
    scope: &mut Scope,
    named: &Named<'_>,
    counted: Counted,
    (set, player): (&ir::ObjectSet, &ir::PlayerRef),
) -> Option<Lowered<Register>> {
    let members = match counted.members {
        Some(members) => members,
        None => sacrificed_members(scope, named.result)?,
    };
    // A card that a replacement put in a hidden zone was discarded, and no
    // record holds it for its owner (rule 701.9c). It has no characteristics,
    // so only a count without a filter would miss it.
    if matches!(members, Members::Cards(_)) && named.filter.is_none() {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("number of one player's discards"),
        )));
    }
    Some((|| {
        let player = players::lower_player(lowering, scope, player)?;
        let (all, selector) = match members {
            Members::LastKnown(all) => (all, SelectorKind::ObjectsInSetControlledByPlayer),
            Members::Cards(all) => (all, SelectorKind::ObjectsInSetOwnedByPlayer),
        };
        let own = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: own,
            selector,
            inputs: vec![all, player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        // Keep the exact pre-move controller partition used by the test.
        // Ownership after the move cannot identify the sacrificing player.
        if let Some(share) = &mut scope.sacrifice_share
            && share.result == named.result
            && share.members.is_none()
            && named.filter.is_none()
            && matches!(named.player, Some(ir::PlayerRef::AbilityController))
            && matches!(members, Members::LastKnown(_))
        {
            share.members = Some(own);
        }
        let own = if let Some(filter) = named.filter.as_ref() {
            let theirs = match members {
                Members::LastKnown(_) => Members::LastKnown(own),
                Members::Cards(_) => Members::Cards(own),
            };
            matched(lowering, scope, theirs, filter)?
        } else {
            own
        };
        let number = scope.emitter.register(ValueType::Int);
        scope.emitter.push(size(number, own));
        Ok(number)
    })())
}

/// The permanents that the sacrifice instruction of `result` sacrificed.
fn sacrificed_members(scope: &mut Scope, result: u32) -> Option<Members> {
    let receipt = scope.receipts.get(&result)?.clone();
    if !matches!(receipt.did, Did::Sacrifice { .. }) || !scope.emitter.in_program(&receipt.made) {
        return None;
    }
    load_after(
        scope,
        &receipt.made,
        vizier_rules::SACRIFICED_OBJECTS_CAPTURE,
        ValueType::ObjectSet,
    )
    .map(Members::LastKnown)
}

/// The card that the discard of `result` discarded, when it discards one.
/// `None` is a result that is no discard of one card.
pub(in crate::oracle_node) fn discarded_one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
) -> Option<Lowered<Register>> {
    if !matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Discard { one: true, .. })
    ) {
        return None;
    }
    let cards = ir::ObjectSet::Transition {
        result: ir::ResultId(result),
        phase: ir::ObjectPhase::Before,
    };
    members(lowering, scope, &cards)
}

/// The objects of that instruction, for a reader of their numbers or
/// qualities: the destroyed permanents as they last existed, or the discarded
/// cards (rules 608.2h and 701.9c). `None` is a set without these members.
pub(in crate::oracle_node) fn members(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    if let Some(cards) = discarded_in_graveyard(lowering, scope, set) {
        return Some(cards);
    }
    let Named {
        result,
        filter,
        player,
        zone,
    } = receipt_set(scope, set)?;
    // One player's share is read only by its number.
    if player.is_some() {
        return None;
    }
    if let Some(zone) = zone {
        let set = reached_set(scope, result, zone)?;
        return Some(match filter {
            Some(filter) => matched(lowering, scope, Members::LastKnown(set), &filter),
            None => Ok(set),
        });
    }
    // Do not bind a receipt that holds no objects.
    if !matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Destroy | Did::Discard { .. })
    ) {
        return None;
    }
    let members = bound(scope, result)?.members?;
    let Some(filter) = filter else {
        let (Members::LastKnown(set) | Members::Cards(set)) = members;
        return Some(Ok(set));
    };
    Some(matched(lowering, scope, members, &filter))
}

/// "Put it from your graveyard onto the battlefield" after a discard: a
/// replacement can take a discarded card to another zone, and that card stays
/// there (rules 400.7j and 701.9c). `None` is another set.
fn discarded_in_graveyard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (source, filter) = if let ir::ObjectSet::Matching { objects, filter } = set {
        (objects.as_ref(), Some(filter))
    } else {
        (set, None)
    };
    let ir::ObjectSet::InZone {
        objects: cards,
        zone: ir::EventZone::Graveyard,
    } = source
    else {
        return None;
    };
    let ir::ObjectSet::Transition { result, .. } = cards.as_ref() else {
        return None;
    };
    if !matches!(
        scope.receipts.get(&result.0).map(|receipt| &receipt.did),
        Some(Did::Discard { .. })
    ) {
        return None;
    }
    let cards = match members(lowering, scope, cards)? {
        Ok(cards) => cards,
        Err(refused) => return Some(Err(refused)),
    };
    let graveyards = match objects::graveyard_cards(
        lowering,
        scope,
        &ir::PlayerSet::All,
        &ir::ObjectFilter::Any,
    ) {
        Ok(graveyards) => graveyards,
        Err(refused) => return Some(Err(refused)),
    };
    let elsewhere = choose_domain::without(scope, cards, graveyards);
    let kept = choose_domain::without(scope, cards, elsewhere);
    Some(match filter {
        Some(filter) => matched(lowering, scope, Members::Cards(kept), filter),
        None => Ok(kept),
    })
}

/// "If you sacrificed a Forest this way", "if the sacrificed creature was a
/// Giant": a permanent that the instruction sacrificed passes the filter, as it
/// last existed (rules 608.2c and 608.2h). A sacrifice that did not happen
/// leaves no permanent, so the test is false. `None` is a condition that tests
/// something other than a sacrificed permanent.
pub(in crate::oracle_node) fn sacrifice_matches(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches {
        object:
            ir::ObjectRef::Result {
                result,
                index: 0,
                phase: ir::ObjectPhase::Before,
            },
        filter,
    } = condition
    else {
        return None;
    };
    // One sacrificed permanent can also be read in an accepted optional part.
    let members = if let Some(set) = sacrificed_one(scope, result.0) {
        Members::LastKnown(set)
    } else if let Some(set) = destroyed_set(scope, result.0) {
        // A test of any permanent is "dies this way", which also asks where
        // the permanent went.
        if matches!(filter, ir::ObjectFilter::Any) {
            let Some(died) = scope.emitter.graveyard_departures(set) else {
                return Some(Err(lowering.refuse(
                    "Condition",
                    condition,
                    NodeCapability::Engine("record of the zone that this permanent reached"),
                )));
            };
            let number = scope.emitter.register(ValueType::Int);
            scope.emitter.push(size(number, died));
            return Some(Ok(super::at_least_one(scope, number)));
        }
        if let Some(gap) = unread_destroyed_test(filter) {
            return Some(Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine(gap),
            )));
        }
        Members::LastKnown(set)
    } else {
        sacrificed_members(scope, result.0)?
    };
    Some(matched(lowering, scope, members, filter).map(|set| {
        let number = scope.emitter.register(ValueType::Int);
        scope.emitter.push(size(number, set));
        super::at_least_one(scope, number)
    }))
}

/// How many permanents that sacrifice instruction sacrificed.
pub(super) fn sacrifice_count(scope: &mut Scope, result: u32) -> Option<Register> {
    let made = &scope.receipts.get(&result)?.made;
    if in_open_branch(scope, made) {
        // The register has no meaning outside that branch, so it is not kept.
        let made = made.clone();
        return Some(sacrificed(scope, &made)?.number);
    }
    Some(bound(scope, result)?.number)
}

/// Whether this operation is in the open branch, such as the body of a "may".
/// The engine records the result of a sacrifice after each batch, also there.
fn in_open_branch(scope: &Scope, made: &Operation) -> bool {
    scope.emitter.depth() > 0 && scope.emitter.current_block().contains(made)
}

/// The members of `set` that a filter accepts, as they last existed.
pub(super) fn last_known(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    predicate: &ir::ObjectFilter,
) -> Lowered<Register> {
    matched(lowering, scope, Members::LastKnown(set), predicate)
}

/// What a set names of one receipt.
#[derive(Clone)]
struct Named<'a> {
    result: u32,
    filter: Option<ir::ObjectFilter>,
    /// "You discarded", "that player sacrificed".
    player: Option<&'a ir::PlayerRef>,
    /// The zone that the text says the objects reached.
    zone: Option<RegionKind>,
}

/// The instruction, the player, the zone and the filter of a set that its
/// receipt can name.
fn receipt_set<'a>(scope: &Scope, set: &'a ir::ObjectSet) -> Option<Named<'a>> {
    let (source, filter) = if let ir::ObjectSet::Matching { objects, filter } = set {
        (objects.as_ref(), Some(filter))
    } else {
        (set, None)
    };
    let (result, phase, player, to) = if let ir::ObjectSet::Transition { result, phase } = source {
        (result.0, phase, None, None)
    } else if let ir::ObjectSet::TransitionWhere {
        result,
        phase,
        to: Some(to),
        ..
    } = source
    {
        (result.0, phase, None, Some(to))
    } else if let ir::ObjectSet::MovedBy {
        result,
        phase,
        player,
    } = source
    {
        (result.0, phase, Some(player), None)
    } else {
        return None;
    };
    // The engine reports the discarded cards themselves, so both phases name
    // the same cards. Another action can change the object that it moves.
    let discard = matches!(
        scope.receipts.get(&result).map(|receipt| &receipt.did),
        Some(Did::Discard { .. })
    );
    let (stated, filter) = match filter {
        Some(filter) => named_zone(filter),
        None => (None, None),
    };
    let zone = to.cloned().or(stated);
    let zone = match zone {
        // A discard names its cards with no zone.
        Some(_) if discard || player.is_some() => return None,
        None if matches!(phase, ir::ObjectPhase::Before) || discard => None,
        Some(ir::EventZone::Graveyard) => Some(RegionKind::Graveyard),
        Some(ir::EventZone::Exile) => Some(RegionKind::Exile),
        Some(ir::EventZone::Battlefield) => Some(RegionKind::Battlefield),
        Some(
            ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Outside
            | ir::EventZone::Ante
            | ir::EventZone::PlanarDeck,
        )
        | None => return None,
    };
    // A filter on the cards of a noted mill or exile reads them where they
    // are, which its own reader does.
    if zone.is_some() && filter.is_some() && scope.batch_moves.contains_key(&result) {
        return None;
    }
    // The destruction of a spell's first instruction has its own binding.
    if zone.is_none()
        && scope
            .destroyed
            .is_some_and(|destroyed| destroyed.result == result)
    {
        return None;
    }
    Some(Named {
        result,
        filter,
        player,
        zone,
    })
}

/// A filter without its one "in that zone" part, and the zone of that part.
fn named_zone(filter: &ir::ObjectFilter) -> (Option<ir::EventZone>, Option<ir::ObjectFilter>) {
    let zone = |filter: &ir::ObjectFilter| {
        if let ir::ObjectFilter::InZone(
            ir::ZoneScope::Shared(zone)
            | ir::ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone,
            },
        ) = filter
        {
            Some(zone.clone())
        } else {
            None
        }
    };
    if let Some(zone) = zone(filter) {
        return (Some(zone), None);
    }
    if let ir::ObjectFilter::AllOf(parts) = filter {
        let mut rest = parts.clone();
        if let Some(at) = rest.iter().position(|part| zone(part).is_some()) {
            let found = zone(&rest.remove(at));
            let rest = if rest.len() == 1 {
                rest.pop()
            } else {
                Some(ir::ObjectFilter::AllOf(rest))
            };
            return (found, rest);
        }
    }
    (None, Some(filter.clone()))
}

/// The receipt of one instruction, bound at its first read.
fn bound(scope: &mut Scope, result: u32) -> Option<Counted> {
    if let Some(counted) = scope.counted.get(&result) {
        return Some(*counted);
    }
    // "You may discard your hand. If you do, draw that many": the count is
    // read in the branch that discards, and it has no meaning outside it. A
    // loop body would count the discards of each earlier visit too.
    if scope.loop_player.is_none()
        && let Some(receipt) = scope.receipts.get(&result)
        && matches!(receipt.did, Did::Discard { .. })
        && in_open_branch(scope, &receipt.made)
    {
        let made = receipt.made.clone();
        return discarded(scope, &made);
    }
    // "You may discard any number of cards. If you do, draw that many": the
    // count is read after the block that discards. The record of the program
    // then holds the cards of this instruction only. The count is loaded at
    // each read, which is in a later block.
    if scope.loop_player.is_none()
        && let Some(receipt) = scope.receipts.get(&result)
        && matches!(receipt.did, Did::Discard { .. })
        && !scope.emitter.in_program(&receipt.made)
        && !scope.emitter.current_block().contains(&receipt.made)
    {
        return discarded_before(scope, &receipt.made.clone());
    }
    let counted = bind(scope, result)?;
    scope.counted.insert(result, counted);
    Some(counted)
}

fn filtered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    members: Option<Members>,
    predicate: &ir::ObjectFilter,
) -> Lowered<Register> {
    let Some(members) = members else {
        return Err(lowering.refuse(
            "ObjectFilter",
            predicate,
            NodeCapability::Engine("no last-known record of the tapped or exiled objects"),
        ));
    };
    let matched = matched(lowering, scope, members, predicate)?;
    let number = scope.emitter.register(ValueType::Int);
    scope.emitter.push(size(number, matched));
    Ok(number)
}

/// The members that a filter accepts.
fn matched(
    lowering: &mut Lowering,
    scope: &mut Scope,
    members: Members,
    predicate: &ir::ObjectFilter,
) -> Lowered<Register> {
    let (set, selected) = match members {
        // The record names each departed permanent with all of its last known
        // characteristics (rule 608.2h).
        Members::LastKnown(set) => (
            set,
            move_results::retained_filter(lowering, scope, predicate)?,
        ),
        // Only a discard names cards, and it keeps those alone that reached a
        // public zone. Each of them has defined characteristics (rule 701.9c).
        Members::Cards(set) => match beside_defined(predicate) {
            Some(rest) => (
                set,
                move_results::card_filter(lowering, scope, &rest, None)?,
            ),
            None => return Ok(set),
        },
    };
    objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, selected)
}

/// A filter without its "has defined characteristics" part, or `None` when it
/// states nothing else.
fn beside_defined(filter: &ir::ObjectFilter) -> Option<ir::ObjectFilter> {
    if matches!(filter, ir::ObjectFilter::HasDefinedCharacteristics) {
        return None;
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return Some(filter.clone());
    };
    let mut rest = parts
        .iter()
        .filter(|part| !matches!(part, ir::ObjectFilter::HasDefinedCharacteristics))
        .cloned()
        .collect::<Vec<_>>();
    if rest.len() > 1 {
        Some(ir::ObjectFilter::AllOf(rest))
    } else {
        rest.pop()
    }
}

fn size(out: Register, set: Register) -> Operation {
    Operation::Query {
        out,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![set],
    }
}

fn bind(scope: &mut Scope, result: u32) -> Option<Counted> {
    if let Some(arrived) = move_results::exiled_arrivals(scope, result) {
        return arrived_in(scope, arrived, RegionKind::Exile);
    }
    let receipt = scope.receipts.get(&result)?.clone();
    if !scope.emitter.in_program(&receipt.made) {
        return None;
    }
    match receipt.did {
        // "Exiled this way" is what reached exile. A move to another zone has
        // no one region that holds its arrivals.
        Did::Always | Did::Counters { .. } | Did::Transform | Did::Attach | Did::Damage => None,
        Did::Move { zone, .. } => {
            let zone = zone?;
            let (proposal, arrived) = scope.emitter.made_move(&receipt.made)?;
            if let Some(noted) = scope.receipts.get_mut(&result) {
                noted.made = proposal;
            }
            arrived_in(scope, arrived, zone)
        }
        Did::Destroy => {
            let (proposal, counted) = destroyed(scope, &receipt.made)?;
            if let Some(noted) = scope.receipts.get_mut(&result) {
                noted.made = proposal;
            }
            Some(counted)
        }
        Did::Sacrifice { .. } => sacrificed(scope, &receipt.made),
        Did::Discard { .. } => discarded(scope, &receipt.made),
        Did::Tap { tapped, .. } => Some(Counted {
            number: changes_tap(scope, &receipt.made, tapped)?,
            members: None,
        }),
    }
}

/// The arrivals that reached the zone, read as the move completes.
fn arrived_in(scope: &mut Scope, arrived: Register, zone: RegionKind) -> Option<Counted> {
    let loaded = scope.emitter.load_of(arrived)?;
    let region = scope.emitter.register(ValueType::Region);
    let there = scope.emitter.register(ValueType::ObjectSet);
    let number = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.require(Capability::CandidateSelection);
    let reads = vec![
        Operation::ResolveRegion {
            out: region,
            kind: zone,
            owner: None,
        },
        Operation::Select {
            out: there,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs: vec![arrived, region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        size(number, there),
    ];
    scope
        .emitter
        .insert_after(&loaded, reads)
        .then_some(Counted {
            number,
            members: None,
        })
}

/// Only an actual destruction counts: an indestructible or regenerated
/// permanent is not destroyed, and a replaced destination still is (rules
/// 701.8b, 701.19a and 702.12b). The proposal returns those objects.
fn destroyed(scope: &mut Scope, made: &Operation) -> Option<(Operation, Counted)> {
    let (reads, proposal, counted) = destruction(scope, made)?;
    scope
        .emitter
        .replace_operation(made, reads)
        .then_some((proposal, counted))
}

/// The operations that take the place of the destruction `made`, the one that
/// destroys and the results that it holds.
fn destruction(
    scope: &mut Scope,
    made: &Operation,
) -> Option<(Vec<Operation>, Operation, Counted)> {
    let Operation::ApplyAction { kind, inputs, .. } = made else {
        return None;
    };
    let kind = *kind;
    let mut reads = Vec::new();
    let inputs = if kind == ActionKind::DestroyObjects {
        inputs.clone()
    } else if kind == ActionKind::DestroyObject
        && let [object, allowed] = inputs.as_slice()
    {
        vec![as_set(scope, *object, &mut reads)?, *allowed]
    } else {
        return None;
    };
    let departed = scope.emitter.register(ValueType::ObjectSet);
    let number = scope.emitter.register(ValueType::Int);
    let proposal = Operation::ProposeEventWithResult {
        out: departed,
        kind: ProposalKind::DestroyObjects,
        inputs,
    };
    scope.emitter.require(Capability::ZoneMoveProposal);
    reads.push(proposal.clone());
    reads.push(size(number, departed));
    scope.emitter.retire_action(kind);
    Some((
        reads,
        proposal,
        Counted {
            number,
            members: Some(Members::LastKnown(departed)),
        },
    ))
}

/// The one permanent that the instruction of `result` sacrificed, as the set
/// that holds it as it last existed (rule 608.2h). The set is empty if nothing
/// was sacrificed. `None` is a result that is no sacrifice of one permanent.
pub(in crate::oracle_node) fn sacrificed_one(scope: &mut Scope, result: u32) -> Option<Register> {
    if let Some(set) = scope.sacrificed.get(&result) {
        return Some(*set);
    }
    let receipt = scope.receipts.get(&result)?.clone();
    let optional = in_open_branch(scope, &receipt.made);
    if !matches!(receipt.did, Did::Sacrifice { one: true, .. })
        || !(optional || scope.emitter.in_program(&receipt.made))
    {
        return None;
    }
    let set = load_after(
        scope,
        &receipt.made,
        vizier_rules::SACRIFICED_OBJECTS_CAPTURE,
        ValueType::ObjectSet,
    )?;
    if !optional {
        scope.sacrificed.insert(result, set);
    }
    Some(set)
}

/// The engine counts the permanents that one batch sacrificed.
fn sacrificed(scope: &mut Scope, made: &Operation) -> Option<Counted> {
    let number = load_after(
        scope,
        made,
        vizier_rules::PERFORMED_SACRIFICES_CAPTURE,
        ValueType::Int,
    )?;
    Some(Counted {
        number,
        members: None,
    })
}

/// The engine counts the discards of the resolution, also those that went to
/// a hidden zone (rule 701.9c). The count read just after the instruction is
/// its own only if nothing before it can discard.
fn discarded(scope: &mut Scope, made: &Operation) -> Option<Counted> {
    if !scope.emitter.emitted_before(made)?.all(cannot_discard) {
        return None;
    }
    let cards = load_after(
        scope,
        made,
        vizier_rules::DISCARDED_CARDS_CAPTURE,
        ValueType::ObjectSet,
    )?;
    // The second load goes between the instruction and the first load.
    let number = load_after(
        scope,
        made,
        vizier_rules::DISCARDED_COUNT_CAPTURE,
        ValueType::Int,
    )?;
    Some(Counted {
        number,
        members: Some(Members::Cards(cards)),
    })
}

/// The cards that the one discard of the program discarded, read at this
/// place. `None` when another operation of the program can discard.
fn discarded_before(scope: &mut Scope, made: &Operation) -> Option<Counted> {
    if scope
        .emitter
        .open_operations()
        .any(|operation| discards_beside(operation, made))
    {
        return None;
    }
    let cards = super::load(
        scope,
        vizier_rules::DISCARDED_CARDS_CAPTURE,
        ValueType::ObjectSet,
    );
    let number = super::load(scope, vizier_rules::DISCARDED_COUNT_CAPTURE, ValueType::Int);
    Some(Counted {
        number,
        members: Some(Members::Cards(cards)),
    })
}

/// Whether `operation` can discard a card other than by `made`.
fn discards_beside(operation: &Operation, made: &Operation) -> bool {
    if operation == made {
        return false;
    }
    let blocks = vizier_rules::register_flow::blocks(operation);
    if blocks.is_empty() {
        return !cannot_discard(operation);
    }
    // These also discard by what they pay or call.
    if matches!(
        operation,
        Operation::PayCost { .. }
            | Operation::NativeCall { .. }
            | Operation::ProposeZoneMoveThen { .. }
    ) && !holds(operation, made)
    {
        return true;
    }
    blocks
        .into_iter()
        .flatten()
        .any(|inner| discards_beside(inner, made))
}

fn holds(operation: &Operation, made: &Operation) -> bool {
    operation == made
        || vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .flatten()
            .any(|inner| holds(inner, made))
}

/// Load a result that the engine records, just after its instruction.
fn load_after(
    scope: &mut Scope,
    made: &Operation,
    tag: u16,
    value_type: ValueType,
) -> Option<Register> {
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    });
    let out = scope.emitter.register(value_type);
    let load = Operation::LoadCapture {
        out,
        capture_tag: tag,
    };
    scope.emitter.insert_after(made, vec![load]).then_some(out)
}

/// An operation that is not listed can discard a card.
pub(in crate::oracle_node) fn cannot_discard(operation: &Operation) -> bool {
    if let Operation::ApplyAction { kind, .. } = operation {
        return matches!(
            kind,
            ActionKind::ShuffleLibrary
                | ActionKind::SearchRegion
                | ActionKind::BindLibrarySelection
                | ActionKind::ReorderLibraryObjects
                | ActionKind::ObjectSelection
                | ActionKind::PlayersObjectSelection
                | ActionKind::SearchBasicLandToBattlefield
                | ActionKind::InspectLibraryTop
                | ActionKind::CreateContinuousEffect
                | ActionKind::SetObjectTapped
                | ActionKind::DestroyObject
                | ActionKind::DestroyObjects
                | ActionKind::SacrificeObject
                | ActionKind::BatchSacrifice
                | ActionKind::MakeDayOrNight
                | ActionKind::PlanarAction
                | ActionKind::RecordGivenGift
                | ActionKind::OpenAttraction
                | ActionKind::BecomeMonarch
        );
    }
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        operation
    {
        return *kind != ProposalKind::Discard;
    }
    !matches!(
        operation,
        Operation::PayCost { .. }
            | Operation::NativeCall { .. }
            | Operation::ProposeZoneMoveThen { .. }
    ) && vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .all(|block| block.iter().all(cannot_discard))
}
