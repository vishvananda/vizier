//! Read the cards that an earlier instruction moved or chose, and filter them
//! with the shared object predicate (rules 400.7j, 608.2h and 701.17c).
//!
//! A simultaneous move of a card set keeps its ordinary form until a later
//! instruction reads it. The first read replaces it with the result-bearing
//! move of the same set to the same region.
//!
//! Work: each read visits the arrivals a fixed number of times. No read scans
//! a zone or the history.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::CardZone;
use super::objects::{self, Objects};
use super::{filter, movement, payment_input, players, trigger, values};

/// The keyword action or destination that names the moved cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Moved {
    /// A milled card is found in the public zone it moved to (701.17c).
    Milled,
    /// An exiled card is one that reached exile.
    Exiled,
}

impl Moved {
    /// The zone that the keyword action or the destination names.
    const fn zone(self) -> ir::EventZone {
        match self {
            Self::Milled => ir::EventZone::Graveyard,
            Self::Exiled => ir::EventZone::Exile,
        }
    }
}

/// One move of cards that later instructions of the program can read.
#[derive(Debug, Clone, Copy)]
pub(super) struct Producer {
    pub(super) moved: Moved,
    /// The arrivals and the destination region, bound by the first read.
    pub(super) receipt: Option<(Register, Register)>,
    /// The move printed one card, so "that card" names all that it moved.
    pub(super) one: bool,
    /// A mill of the controller, whose cards are in the controller's
    /// graveyard.
    pub(super) own_mill: bool,
    /// The cards of all players, so they are in several graveyards.
    pub(super) several_graveyards: bool,
}

/// The operands of one simultaneous move of a set.
pub(super) struct Batch {
    pub cards: Register,
    pub region: Register,
    pub controller: Register,
    /// The reads of the move's own operands, which stay before it.
    pub reads: Vec<Operation>,
    /// The constant that makes the objects enter tapped.
    pub tapped: Option<Register>,
    /// The declared most number of objects that the move takes.
    pub maximum: u16,
}

/// The exact forms that `Objects::each` with `movement::lower_move` and the
/// move of a found library set emit for a plain move of every member.
pub(super) fn batch_move(operation: &Operation) -> Option<Batch> {
    let (prefix, each) = if let Operation::Simultaneous { operations, .. } = operation {
        let (each, prefix) = operations.split_last()?;
        (prefix, each)
    } else {
        (&[][..], operation)
    };
    let Operation::ForEach {
        collection,
        item,
        maximum,
        operations,
        ..
    } = each
    else {
        return None;
    };
    let [first, body @ .., proposal] = operations.as_slice() else {
        return None;
    };
    let Operation::AsTarget { out: target, input } = first else {
        return None;
    };
    let Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs,
    } = proposal
    else {
        return None;
    };
    let (object, region, controller, tapped) = match inputs.as_slice() {
        [object, region, controller] => (object, region, controller, None),
        [object, region, controller, tapped] => (object, region, controller, Some(*tapped)),
        _ => return None,
    };
    if input != item || object != target || controller == target {
        return None;
    }
    let mut reads = Vec::new();
    for read in prefix.iter().chain(body) {
        let own = if let Operation::ResolveRegion {
            out, owner: None, ..
        } = read
        {
            out == region
        } else if let Operation::ConstBool { out, value: true } = read {
            Some(*out) == tapped
        } else {
            false
        };
        if !own {
            return None;
        }
        reads.push(read.clone());
    }
    // The tapped operand is a constant of the move itself.
    if tapped.is_some_and(|tapped| {
        !reads
            .iter()
            .any(|read| matches!(read, Operation::ConstBool { out, .. } if *out == tapped))
    }) {
        return None;
    }
    Some(Batch {
        cards: *collection,
        region: *region,
        controller: *controller,
        reads,
        tapped,
        maximum: *maximum,
    })
}

/// Whether the noted card move of `result` moved one printed card, so that
/// "that card" names all that it moved.
pub(super) fn moved_one(scope: &Scope, result: u32) -> bool {
    scope
        .batch_moves
        .get(&result)
        .is_some_and(|producer| producer.one && producer.receipt.is_some())
}

/// The arrivals of a mill of one card by the controller, which "that card"
/// names (rule 400.7j). The first read makes the mill report them.
pub(super) fn milled_card(scope: &mut Scope, result: u32) -> Option<Register> {
    let producer = *scope.batch_moves.get(&result)?;
    if !(producer.own_mill && producer.one) {
        return None;
    }
    if let Some((arrivals, _)) = producer.receipt {
        return Some(arrivals);
    }
    let receipt = scope.emitter.bind_batch_arrivals(result)?;
    scope.batch_moves.insert(
        result,
        Producer {
            receipt: Some(receipt),
            ..producer
        },
    );
    Some(receipt.0)
}

/// "Return that card from your graveyard": the one card that the controller
/// milled, while it is in their graveyard. A replacement can send it to
/// another zone instead (rule 614.1a); the set is then empty. `None` is
/// another object set.
pub(super) fn milled_card_in_graveyard(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Register> {
    let ir::ObjectSet::InZone {
        objects: named,
        zone: ir::EventZone::Graveyard,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = named.as_ref()
    else {
        return None;
    };
    let arrived = milled_card(scope, result.0)?;
    let owner = scope.controller();
    let graveyard = movement::resolve_region(scope, RegionKind::Graveyard, Some(owner));
    Some(members(scope, arrived, graveyard))
}

/// Record the arrival of the one card that the controller milled, which the
/// mill already reports.
pub(super) fn own_mill_arrived(scope: &mut Scope, result: u32, receipt: (Register, Register)) {
    scope.batch_moves.insert(
        result,
        Producer {
            moved: Moved::Milled,
            receipt: Some(receipt),
            one: true,
            own_mill: true,
            several_graveyards: false,
        },
    );
}

/// Note a mill or an exile of cards after it was lowered. A move in a branch
/// or a loop, or one of another shape, is not noted and cannot be read.
pub(super) fn remember(scope: &mut Scope, result: u32, operation: &ir::Operation) {
    if result == u32::MAX
        || scope.batch_moves.contains_key(&result)
        || scope.transitions_after.contains_key(&result)
        || scope.transition_producers.contains(&result)
    {
        return;
    }
    let Some(moved) = moved_cards(scope, operation) else {
        return;
    };
    if scope.emitter.remember_batch(result) {
        scope.batch_moves.insert(
            result,
            Producer {
                moved,
                receipt: None,
                one: matches!(
                    operation,
                    ir::Operation::Mill {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(1),
                    }
                ),
                own_mill: matches!(
                    operation,
                    ir::Operation::Mill {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        ..
                    }
                ),
                several_graveyards: matches!(
                    operation,
                    ir::Operation::Mill {
                        players: ir::PlayerSet::All
                            | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                        ..
                    }
                ),
            },
        );
    }
}

fn moved_cards(scope: &Scope, operation: &ir::Operation) -> Option<Moved> {
    if matches!(operation, ir::Operation::Mill { .. }) {
        return Some(Moved::Milled);
    }
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                ..
            },
        ..
    } = operation
    else {
        return None;
    };
    // Only cards can arrive from these sources. A move of permanents can put
    // a token in exile, and the AST does not say whether a later count asks
    // for cards (rule 111.6).
    let cards_only = if let ir::ObjectSet::Targets(slot) = objects {
        scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| scope.bindings.card_targets.contains(&group.targets))
    } else {
        // The top card of each library is a card too, and so is each card
        // of a hand.
        matches!(
            objects,
            ir::ObjectSet::LibraryTops(_)
                | ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Players {
                        zone: ir::EventZone::Hand,
                        ..
                    },
                    kind: ir::ObjectKind::Card,
                    ..
                }
                | ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Graveyard)
                        | ir::ZoneScope::Players {
                            zone: ir::EventZone::Graveyard,
                            ..
                        },
                    kind: ir::ObjectKind::Card,
                    ..
                }
        ) || chosen_cards(scope, objects)
    };
    cards_only.then_some(Moved::Exiled)
}

/// Whether the set is what a search found, or what a choice took from the
/// cards of one zone. Only cards can be in it.
fn chosen_cards(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Selected(result) = objects else {
        return false;
    };
    scope.card_selections.contains_key(&result.0)
        || scope.card_choices.contains(&result.0)
        || scope.searched_domains.contains_key(&result.0)
        || super::search::searched_selection(scope, result.0)
}

/// Whether the set can hold only cards, whatever the game does.
pub(super) fn cards_only(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Matching { objects, .. } = objects {
        cards_only(objects)
    } else if let ir::ObjectSet::InZone { objects, zone } = objects {
        matches!(zone, ir::EventZone::Hand | ir::EventZone::Library) || cards_only(objects)
    } else {
        matches!(
            objects,
            ir::ObjectSet::Observed(_)
                | ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    ..
                }
        )
    }
}

/// The move that a set of arrivals names, and the zone when the text names
/// one: "each card put into a graveyard this way". A card that a replacement
/// sent to another zone is not in that set (rule 400.7j).
pub(super) const fn arrival_source(
    objects: &ir::ObjectSet,
) -> Option<(u32, Option<&ir::EventZone>)> {
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    {
        return Some((result.0, None));
    }
    if let ir::ObjectSet::TransitionWhere {
        result,
        phase: ir::ObjectPhase::After,
        from: None,
        to: Some(zone),
    } = objects
    {
        return Some((result.0, Some(zone)));
    }
    None
}

/// The arrivals of a noted move, in their new public zones. `None` is a
/// result that no noted move made.
pub(super) fn arrivals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    result: u32,
) -> Option<Lowered<Register>> {
    let producer = *scope.batch_moves.get(&result)?;
    let named = arrival_source(objects).and_then(|(_, zone)| zone);
    if named.is_some_and(|zone| *zone != producer.moved.zone()) {
        return None;
    }
    Some(read_arrivals(lowering, scope, objects, result, producer))
}

/// The arrivals register and the destination region of a noted move. The
/// first read makes the move report them.
fn bound(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    result: u32,
    producer: Producer,
) -> Lowered<(Register, Register)> {
    // Inside the process the pass reads its own cards.
    if scope.pass_moves.contains(&result) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("cards that each pass of a repeated process moved"),
        ));
    }
    if let Some(receipt) = producer.receipt {
        return Ok(receipt);
    }
    let receipt = scope.emitter.bind_batch_arrivals(result).ok_or_else(|| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("move arrivals of a batch that no step can report"),
        )
    })?;
    scope.batch_moves.insert(
        result,
        Producer {
            receipt: Some(receipt),
            ..producer
        },
    );
    Ok(receipt)
}

/// Whether every moved card is still where it arrived, as far as the program
/// shows, or the text asks only for those that are.
fn stayed(scope: &Scope, moved: Register, producer: Producer) -> bool {
    scope.zone_restriction == Some(producer.moved.zone())
        || scope
            .emitter
            .after_load(moved)
            .is_some_and(|mut later| later.all(|operation| keeps_cards(operation, producer.moved)))
}

/// Run a read of the moved cards. A card that left its new zone is a new
/// object, which no action finds (rule 400.7). A number or a test still
/// counts it (rule 608.2h), so after another card moved, those are selected
/// right after the move.
fn read_moved(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    moved: Register,
    producer: Producer,
    read: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<Register>,
) -> Lowered<Register> {
    if !scope.past_read || stayed(scope, moved, producer) {
        return read(lowering, scope);
    }
    scope.emitter.open_block();
    let selected = read(lowering, scope);
    let reads = scope.emitter.close_block();
    if !scope.emitter.insert_after_load(moved, reads) {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("cards of a move read after another card moved"),
        ));
    }
    selected
}

fn read_arrivals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    result: u32,
    producer: Producer,
) -> Lowered<Register> {
    let (moved, destination) = bound(lowering, scope, objects, result, producer)?;
    read_moved(lowering, scope, objects, moved, producer, |_, scope| {
        Ok(arrived_members(
            scope,
            objects,
            (moved, destination),
            producer,
        ))
    })
}

/// The moved cards that are in the zone that they reached.
fn arrived_members(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    (moved, destination): (Register, Register),
    producer: Producer,
) -> Register {
    // "Cards exiled this way" are those that reached exile, also when the
    // text does not name the zone again (rule 400.7j).
    let arrived = if producer.several_graveyards {
        in_graveyards(scope, moved)
    } else {
        members(scope, moved, destination)
    };
    let named = arrival_source(objects).is_some_and(|(_, zone)| zone.is_some());
    if named || producer.moved == Moved::Exiled {
        return arrived;
    }
    // A replacement can send a milled card to exile. A card that reached a
    // hidden zone is not found (rule 701.17c).
    let exile = movement::resolve_region(scope, RegionKind::Exile, None);
    let exiled = members(scope, moved, exile);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::UnionOfOrderedObjectSubsets,
        inputs: vec![moved, arrived, exiled],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn members(scope: &mut Scope, set: Register, region: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![set, region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn in_graveyards(scope: &mut Scope, set: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInGraveyards,
        inputs: vec![set],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// Whether this operation leaves every moved card where it arrived. An
/// operation that is not listed can move cards.
fn keeps_cards(operation: &Operation, moved: Moved) -> bool {
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations
            .iter()
            .chain(else_operations)
            .all(|operation| keeps_cards(operation, moved));
    }
    if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
        operation
    {
        return operations
            .iter()
            .all(|operation| keeps_cards(operation, moved));
    }
    // A sacrifice moves only permanents (rule 701.21a), and no moved card
    // that reached a graveyard or exile is one.
    if let Operation::ApplyAction {
        kind: ActionKind::BatchSacrifice,
        ..
    } = operation
    {
        return true;
    }
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        operation
    {
        // A draw can be replaced by dredge, which takes a card out of a
        // graveyard. It cannot take one out of exile.
        return matches!(
            kind,
            ProposalKind::Damage
                | ProposalKind::LifeChange
                | ProposalKind::CounterChange
                | ProposalKind::CreateToken
                | ProposalKind::CreateTokenCopy
                | ProposalKind::Reveal
                | ProposalKind::TapState
                | ProposalKind::RecordChosenValue
        ) || (*kind == ProposalKind::Draw && moved == Moved::Exiled);
    }
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstSubtype { .. }
            | Operation::ConstDuration { .. }
            | Operation::LoadCapture { .. }
            | Operation::Capture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            // A permission to play cards leaves them where they are.
            | Operation::EmitPlayPermission { .. }
            // The answer of a player, also to "may", moves nothing.
            | Operation::Choose { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::AsObjectSet { .. }
            | Operation::AsTarget { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
    )
}

/// Whether the instruction of this result is a noted mill by the controller.
pub(super) fn milled_by_controller(scope: &Scope, result: u32) -> bool {
    scope
        .batch_moves
        .get(&result)
        .is_some_and(|producer| producer.own_mill)
}

/// Whether the instruction of this result is a noted mill, of the controller
/// or of several players.
pub(super) fn milled(scope: &Scope, result: u32) -> bool {
    scope
        .batch_moves
        .get(&result)
        .is_some_and(|producer| producer.moved == Moved::Milled)
}

/// Whether an instruction of this result is a noted exile of cards.
pub(super) fn exiled(scope: &Scope, result: u32) -> bool {
    scope
        .batch_moves
        .get(&result)
        .is_some_and(|producer| producer.moved == Moved::Exiled)
}

/// Whether the noted exile of this result printed one card.
pub(super) fn exiled_one(scope: &Scope, result: u32) -> bool {
    scope
        .batch_moves
        .get(&result)
        .is_some_and(|producer| producer.moved == Moved::Exiled && producer.one)
}

/// "Exile the top card of your library. If it's a land card": the card that
/// this exile of one card put into exile (rule 400.7j).
pub(super) fn exiled_card(scope: &mut Scope, result: u32) -> Option<Register> {
    if !exiled_one(scope, result) {
        return None;
    }
    let arrived = exiled_arrivals(scope, result)?;
    Some(objects::in_region(scope, arrived, 1, RegionKind::Exile))
}

/// The arrivals of a noted exile of cards, for a count. It binds the move as a
/// read does. `None` is another result.
pub(super) fn exiled_arrivals(scope: &mut Scope, result: u32) -> Option<Register> {
    let producer = *scope.batch_moves.get(&result)?;
    if producer.moved != Moved::Exiled {
        return None;
    }
    if let Some((arrived, _)) = producer.receipt {
        return Some(arrived);
    }
    let receipt = scope.emitter.bind_batch_arrivals(result)?;
    scope.batch_moves.insert(
        result,
        Producer {
            receipt: Some(receipt),
            ..producer
        },
    );
    Some(receipt.0)
}

/// "... cards among the moved cards that match". `None` is another object set.
/// A move without a noted receipt stays with the arms that read a checked
/// transition.
pub(super) fn matching(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    let ir::ObjectSet::Matching {
        objects: source,
        filter,
    } = objects
    else {
        return None;
    };
    // A description of described cards asks for both.
    let both;
    let (source, filter) = if let ir::ObjectSet::Matching {
        objects: source,
        filter: inner,
    } = source.as_ref()
    {
        both = ir::ObjectFilter::AllOf(vec![inner.clone(), filter.clone()]);
        (source, &both)
    } else {
        (source, filter)
    };
    let (result, named) =
        arrival_source(source).or_else(|| Some((milled_record(scope, source)?, None)))?;
    let producer = *scope.batch_moves.get(&result)?;
    if named.is_some_and(|zone| *zone != producer.moved.zone()) {
        return None;
    }
    Some(matching_arrivals(
        lowering, scope, source, result, producer, filter,
    ))
}

/// Some of the cards that a noted mill put into public zones.
pub(super) fn milled_matching(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::Matching { objects, .. }
        if milled_record(scope, objects).is_some())
}

/// "Cards milled this way" also names the record of a mill that no choice
/// selected from.
fn milled_record(scope: &Scope, objects: &ir::ObjectSet) -> Option<u32> {
    let (ir::ObjectSet::Recorded(result) | ir::ObjectSet::Selected(result)) = objects else {
        return None;
    };
    (!scope.selections.contains_key(&result.0)
        && scope.batch_moves.get(&result.0)?.moved == Moved::Milled)
        .then_some(result.0)
}

fn matching_arrivals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    result: u32,
    producer: Producer,
    filter: &ir::ObjectFilter,
) -> Lowered<Objects> {
    // The receipt of an exile holds the cards that reached exile, so the
    // filter or the set must ask for exactly those.
    let named = arrival_source(source).is_some_and(|(_, zone)| zone.is_some());
    let zone = match producer.moved {
        Moved::Milled => None,
        Moved::Exiled if named => None,
        Moved::Exiled => Some(CardZone::Exile),
    };
    let receipt = lowering.field("objects", |lowering| {
        bound(lowering, scope, source, result, producer)
    })?;
    let out = read_moved(
        lowering,
        scope,
        source,
        receipt.0,
        producer,
        |lowering, scope| {
            let selected = arrival_filter(lowering, scope, filter, zone)?;
            let set = arrived_members(scope, source, receipt, producer);
            objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, selected)
        },
    )?;
    Ok(Objects::Set(out, MAXIMUM_BOUNDED_ITEMS))
}

/// The filter of the arrivals of a move. The receipt of an exile holds the
/// cards that reached exile and no others, so "a land card exiled this way"
/// needs no zone of its own (rule 406.2).
fn arrival_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    zone: Option<CardZone>,
) -> Lowered<filter::Filter> {
    card_test(lowering, scope, filter, zone, zone == Some(CardZone::Exile))
}

/// A filter on the characteristics of a card outside the battlefield. The
/// filter names exactly the zone that the caller's objects are in.
pub(super) fn card_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    zone: Option<CardZone>,
) -> Lowered<filter::Filter> {
    card_test(lowering, scope, filter, zone, false)
}

/// `implied` says that the objects are known to be in `zone`, so that a
/// filter which names no zone describes them too.
fn card_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
    zone: Option<CardZone>,
    implied: bool,
) -> Lowered<filter::Filter> {
    lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            names: true,
            card_subtypes: true,
            exile: zone == Some(CardZone::Exile),
            ..filter::Reads::default()
        };
        let selected = filter::lower_reading(lowering, scope, reads, filter)?;
        let mut card = selected.zone == zone || implied && selected.zone.is_none();
        if let Some(predicate) = &selected.predicate {
            card &=
                super::card_choice::holds_on_cards(predicate, false, super::card_choice::on_a_card);
        }
        if card {
            Ok(selected)
        } else {
            Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Engine("this test of a card outside the battlefield"),
            ))
        }
    })
}

/// A count of matching cards among a cost object or a revealed hand. These
/// sets are read only and never become recipients. `None` is another source.
pub(super) fn counted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<Register>> {
    if let ir::ObjectSet::CostObjects {
        payment,
        component,
        view: ir::CostObjectView::Performed,
        phase: ir::ObjectPhase::Before,
    } = source
    {
        // One cost object has one identity. The shared reader checks that
        // this frame's payment supplies it and binds it once.
        let reference = ir::ObjectRef::Query {
            objects: Box::new(ir::ObjectSet::CostObjects {
                payment: payment.clone(),
                component: component.clone(),
                view: ir::CostObjectView::Inputs,
                phase: ir::ObjectPhase::Before,
            }),
            index: 0,
        };
        let paid = payment_input::object(scope, &reference)?;
        return Some(super::object_test::read_paid(
            lowering,
            scope,
            |lowering, scope| matching_paid(lowering, scope, paid, filter),
        ));
    }
    let owner = hand_owner(source)?;
    let (revealed_owner, cards) = scope.revealed_hand.take()?;
    Some(matching_revealed(
        lowering,
        scope,
        source,
        (owner, revealed_owner, cards),
        filter,
    ))
}

/// The paid object can have left its zone, so only characteristics that its
/// last known information holds are tested (rule 608.2h).
fn matching_paid(
    lowering: &mut Lowering,
    scope: &mut Scope,
    paid: Register,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let selected = retained_filter(lowering, scope, filter)?;
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: paid,
    });
    objects::select_matching(lowering, scope, set, 1, selected)
}

/// A filter on what a departed object last was (rule 608.2h).
pub(super) fn retained_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            computed: true,
            ..filter::Reads::default()
        };
        let selected = filter::lower_reading(lowering, scope, reads, filter)?;
        if selected.zone.is_some() || !selected.predicate.as_ref().is_none_or(trigger::last_known) {
            return Err(lowering.refuse(
                "ObjectFilter",
                filter,
                NodeCapability::Slot("retained object filter"),
            ));
        }
        Ok(selected)
    })
}

/// The whole hand of one player, which an earlier instruction can reveal.
fn hand_owner(objects: &ir::ObjectSet) -> Option<&ir::PlayerSet> {
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players,
                zone: ir::EventZone::Hand,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects
    else {
        return None;
    };
    Some(players)
}

fn matching_revealed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    (owner, revealed_owner, cards): (&ir::PlayerSet, Register, Register),
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    if players::lower_single_player(lowering, scope, owner)? != revealed_owner {
        return Err(lowering.refuse(
            "ObjectSet",
            source,
            NodeCapability::Binding("revealed hand owner"),
        ));
    }
    let selected = card_filter(lowering, scope, filter, None)?;
    objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, selected)
}

/// Whether this instruction draws a card for each matching card of a revealed
/// hand, so that the revelation must stay bound.
pub(super) fn reads_revealed_hand(instruction: &ir::Instruction) -> bool {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Draw {
                amount: ir::Expr::CountObjects(counted),
                ..
            },
        ..
    } = instruction
    else {
        return false;
    };
    matches!(counted.as_ref(), ir::ObjectSet::Matching { objects, .. } if hand_owner(objects).is_some())
}

/// "Exile the top X cards of a library" with a computed X. X is read once, as
/// the instruction starts. Zero and negative X take no card (rule 107.1b),
/// and a short library gives all its cards. The result-bearing move commits
/// before a later instruction reads the library. `None` is another move.
pub(super) fn exile_computed_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::ObjectSet::Take {
        objects: pool,
        count,
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    // A printed number with no later instruction keeps the plain move. A
    // later instruction needs the arrivals and the commit boundary.
    if matches!(count, ir::Expr::Constant(_)) && scope.extent == Extent::Whole {
        return None;
    }
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = pool.as_ref()
    else {
        return None;
    };
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    // Each visit of a player loop moves its part of one event.
    if super::take::own_zone_of_a_visit(scope, player) {
        return None;
    }
    Some(exile_top(lowering, scope, objects, player, count))
}

fn exile_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    player: &ir::PlayerRef,
    count: &ir::Expr,
) -> Lowered<()> {
    // A chosen mode resolves instruction by instruction, so its own move is
    // committed before the next instruction reads the arrivals (rule 608.2c).
    let mode = scope.resolution == Resolution::Other && !scope.owns_program;
    if scope.loop_player.is_some() || scope.resolution == Resolution::Other && !mode {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("library move sequence across steps"),
        ));
    }
    let owner = lowering.field("objects", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let amount = lowering.field("count", |lowering| {
        values::nonnegative(lowering, scope, count)
    })?;
    let cards = objects::top_cards(scope, library, amount, MAXIMUM_BOUNDED_ITEMS);
    let exile = movement::resolve_region(scope, RegionKind::Exile, None);
    let (moves, arrived) = scope
        .emitter
        .move_arrivals(cards, exile, owner, None)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("library move sequence across steps"),
            )
        })?;
    for operation in moves {
        scope.emitter.push(operation);
    }
    super::card_sets::left_by_top_move(scope);
    // A branch holds its receipt until its block ends, and so does one pass of a
    // repeated process. Another loop block runs the move again, so one receipt
    // cannot hold its arrivals.
    if (scope.emitter.depth() == scope.branch_blocks || scope.emitter.holds_receipts())
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope.batch_moves.insert(
            result,
            Producer {
                moved: Moved::Exiled,
                receipt: Some((arrived, exile)),
                one: matches!(count, ir::Expr::Constant(1)),
                own_mill: false,
                several_graveyards: false,
            },
        );
    }
    Ok(())
}
