//! "That much", "that creature" and "this way": what an earlier instruction of
//! the resolution really did, after replacement and prevention (rules 608.2c,
//! 614.1a and 615.1). The engine keeps a running total of each kind of result,
//! so the result of one instruction is the total after it less the total before
//! it. This holds for one recipient, for several and for a repeated
//! instruction, also in a branch or a loop.
//!
//! Work: one note for each instruction, and one scan of the program for each
//! read.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate,
    Operation, Program, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
    choice_prefix::read_only,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Mark;

/// One instruction: the operations by which it changes the game, the total
/// that counts what it did, and whether it puts at most one object onto the
/// battlefield.
#[derive(Debug, Clone)]
pub(super) struct Instruction {
    effects: Vec<Operation>,
    total: u16,
    one: bool,
    /// The entries came from a token-creation instruction.
    creates: bool,
    reach: Reach,
}

/// What an instruction moves, for an ability that a later one creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Permanents,
    /// Only cards that are not on the battlefield.
    Cards,
    /// At most one such card.
    OneCard,
}

fn reach(scope: &Scope, operation: &ir::Operation) -> Reach {
    fn of(scope: &Scope, objects: &ir::ObjectSet) -> Reach {
        if let ir::ObjectSet::InZone { zone, objects } = objects {
            if *zone == ir::EventZone::Battlefield {
                Reach::Permanents
            } else if matches!(objects.as_ref(), ir::ObjectSet::One(_)) {
                Reach::OneCard
            } else {
                Reach::Cards
            }
        } else if let ir::ObjectSet::One(ir::ObjectRef::Query { objects, .. }) = objects {
            if of(scope, objects) == Reach::Permanents {
                Reach::Permanents
            } else {
                Reach::OneCard
            }
        } else if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects
            && scope
                .bindings
                .target(slot.0, *index)
                .is_some_and(|target| scope.bindings.card_targets.contains(&target.register))
        {
            Reach::OneCard
        } else {
            Reach::Permanents
        }
    }
    if let ir::Operation::Move { objects, .. } = operation {
        of(scope, objects)
    } else if matches!(operation, ir::Operation::Mill { .. }) {
        Reach::Cards
    } else {
        Reach::Permanents
    }
}

/// Whether the instruction of `result` moved at most one object.
pub(super) fn moved_at_most_one(scope: &Scope, result: u32) -> bool {
    scope
        .performed
        .get(&result)
        .is_some_and(|made| made.one || made.reach == Reach::OneCard)
}

/// The operations of the earlier instructions that moved only such cards.
pub(super) fn card_moves(scope: &Scope) -> Vec<Operation> {
    scope
        .performed
        .values()
        .chain(&scope.unnumbered)
        .filter(|instruction| instruction.reach != Reach::Permanents)
        .flat_map(|instruction| current_effects(scope, instruction))
        .collect()
}

/// Whether a move takes at most one object.
pub(super) fn takes_one(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    if matches!(objects, ir::ObjectSet::One(_)) {
        true
    } else if let ir::ObjectSet::Targets(slot) = objects {
        scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.maximum == 1)
    } else if let ir::ObjectSet::Selected(selected) = objects {
        matches!(scope.selections.get(&selected.0), Some((_, 1)))
    } else if let ir::ObjectSet::Recorded(result) = objects {
        super::receipt::one_sacrificed(scope, result.0)
    } else if let ir::ObjectSet::Take {
        count: ir::Expr::Constant(1),
        ..
    } = objects
    {
        true
    } else if let ir::ObjectSet::InZone { objects, .. } = objects
        && super::scan::one(scope, objects).is_some()
    {
        // The one card that a scan stops at.
        true
    } else {
        super::card_sets::narrows_one(scope, objects)
    }
}

/// Whether the instruction of `result` made or conjured at most one object.
pub(super) fn made_one(scope: &Scope, result: u32) -> bool {
    scope.performed.get(&result).is_some_and(|made| made.one)
}

/// The mark of a conjure, whose new cards a later instruction can name. It
/// is no capture: a query after the instruction reads them.
const CONJURED: u16 = u16::MAX;

/// The mark of an instruction that moves objects and has no other total. It
/// is no capture: its objects are read from the arrivals and departures.
const MOVED: u16 = u16::MAX - 1;

/// The mark of a destruction or a sacrifice. It is no capture: its number
/// is that of the permanents that left the battlefield.
const TAKEN: u16 = u16::MAX - 2;

/// The mark of an exchange of life totals. It is no capture: its number is
/// the life that the controller lost by it (rules 119.5 and 701.12c).
const EXCHANGED: u16 = u16::MAX - 3;

/// A normal counter of a single targeted spell. This is an internal marker,
/// never a capture tag. Its number is read at the counter instruction.
const SPELL_COUNTER: u16 = u16::MAX - 4;

/// Oracle IR does not say in which zone the text looks for what a
/// destruction or a sacrifice took. The record of a draw and a discard
/// holds the drawn cards as well as the discarded ones.
fn unnamed(operation: &ir::Operation) -> bool {
    if let ir::Operation::WithSelections { action, .. } = operation {
        return unnamed(action);
    }
    matches!(
        operation,
        ir::Operation::Destroy { .. }
            | ir::Operation::Sacrifice { .. }
            | ir::Operation::DrawThenDiscard { .. }
    )
}

/// Whether the instruction can change the zone of an object.
fn moves(operation: &ir::Operation) -> bool {
    // A choice before the action is a part of it.
    if let ir::Operation::WithSelections { action, .. } = operation {
        return moves(action);
    }
    matches!(
        operation,
        ir::Operation::Move { .. }
            | ir::Operation::Mill { .. }
            | ir::Operation::Surveil { .. }
            | ir::Operation::Discard { .. }
            | ir::Operation::DiscardObjects { .. }
            | ir::Operation::DiscardAllBut { .. }
            | ir::Operation::DrawThenDiscard { .. }
            | ir::Operation::Draw { .. }
            | ir::Operation::Destroy { .. }
            | ir::Operation::Sacrifice { .. }
            | ir::Operation::ExileLibraryUntil { .. }
    )
}

/// The total for an instruction whose result a later one can read, and whether
/// that result is at most one object.
fn total(scope: &Scope, operation: &ir::Operation) -> Option<(u16, bool)> {
    let entries = vizier_rules::PERFORMED_ENTRIES_CAPTURE;
    if let ir::Operation::Counter {
        objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }),
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = operation
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && let Some(target) = scope.bindings.target(slot.0, *index)
        && scope.bindings.spell_targets.contains(&target.register)
    {
        return Some((SPELL_COUNTER, false));
    }
    if let ir::Operation::Conjure { card, count, .. } = operation {
        let one = matches!(count, ir::Expr::Constant(1))
            && match card {
                ir::ConjuredCard::Duplicate(objects) => takes_one(scope, objects),
                ir::ConjuredCard::DuplicateLastKnown(..)
                | ir::ConjuredCard::Named(..)
                | ir::ConjuredCard::Spellbook { .. }
                | ir::ConjuredCard::Random(..)
                | ir::ConjuredCard::OneOf(..)
                | ir::ConjuredCard::SpellbookMatching { .. } => true,
                ir::ConjuredCard::Each(..) => false,
            };
        Some((CONJURED, one))
    } else if matches!(operation, ir::Operation::DealDamage { .. }) {
        Some((vizier_rules::PERFORMED_DAMAGE_CAPTURE, false))
    } else if matches!(
        operation,
        ir::Operation::PutCounters { .. }
            | ir::Operation::Keyword {
                action: ir::KeywordAction::Proliferate { .. },
                ..
            }
    ) {
        Some((vizier_rules::PERFORMED_COUNTERED_CAPTURE, false))
    } else if matches!(operation, ir::Operation::MoveCounters { .. }) {
        // "Counters moved this way" are those that left.
        Some((vizier_rules::PERFORMED_COUNTERS_TAKEN_CAPTURE, false))
    } else if matches!(operation, ir::Operation::LoseLife { .. }) {
        Some((vizier_rules::PERFORMED_LIFE_LOSS_CAPTURE, false))
    } else if matches!(operation, ir::Operation::GainLife { .. }) {
        Some((vizier_rules::PERFORMED_LIFE_GAIN_CAPTURE, false))
    } else if matches!(operation, ir::Operation::Draw { .. }) {
        Some((vizier_rules::PERFORMED_DRAWS_CAPTURE, false))
    } else if matches!(
        operation,
        ir::Operation::Discard { .. } | ir::Operation::DiscardAllBut { .. }
    ) {
        Some((vizier_rules::DISCARDED_COUNT_CAPTURE, false))
    } else if matches!(
        operation,
        ir::Operation::Move {
            destination: ir::MovementDestination::Library { .. },
            ..
        }
    ) {
        Some((vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE, false))
    } else if matches!(
        operation,
        ir::Operation::Move {
            destination: ir::MovementDestination::OwnersHand(..),
            ..
        }
    ) {
        Some((vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE, false))
    } else if matches!(
        operation,
        ir::Operation::CreateTokens { .. }
            | ir::Operation::Keyword {
                action: ir::KeywordAction::Populate { .. },
                ..
            }
    ) {
        Some((entries, false))
    } else if let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::Battlefield { .. },
        ..
    } = operation
    {
        Some((entries, takes_one(scope, objects)))
    } else if let ir::Operation::Manifest {
        source:
            ir::ManifestSource::TopOfLibrary {
                count: ir::Expr::Constant(count),
                ..
            },
        ..
    } = operation
    {
        Some((entries, *count == 1))
    } else if matches!(
        operation,
        ir::Operation::Keyword {
            action: ir::KeywordAction::ManifestDread { times: None },
            ..
        }
    ) {
        Some((entries, true))
    } else if matches!(
        operation,
        ir::Operation::Destroy { .. } | ir::Operation::Sacrifice { .. }
    ) {
        Some((TAKEN, false))
    } else if matches!(
        operation,
        ir::Operation::TowardPlayer {
            action: ir::PlayerPairAction::ExchangeLife,
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            ..
        }
    ) {
        Some((EXCHANGED, false))
    } else {
        None
    }
}

/// Note the operations of a lowered instruction. A note changes nothing.
pub(super) fn note(scope: &mut Scope, result: u32, operation: &ir::Operation, mark: Mark) {
    scope.performed.remove(&result);
    scope.movers.remove(&result);
    scope.unnamed.remove(&result);
    if moves(operation) {
        scope.movers.insert(result);
    }
    if unnamed(operation) {
        scope.unnamed.insert(result);
    }
    // "That player exiles it": a set that names the stack as the origin of
    // this move is of the event's spell.
    if matches!(
        operation,
        ir::Operation::Move {
            objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
            ..
        }
    ) {
        scope.stack_movers.insert(result);
    }
    let Some((total, one)) =
        total(scope, operation).or_else(|| moves(operation).then_some((MOVED, false)))
    else {
        return;
    };
    let Some(emitted) = scope.emitter.emitted_since(mark) else {
        return;
    };
    let mut effects = Vec::new();
    for emitted in emitted {
        changes(emitted, &mut effects);
    }
    // A read of an earlier result can add operations before the mark, and the
    // mark then reaches back to the change of that instruction.
    for earlier in scope.performed.values() {
        let earlier = current_effects(scope, earlier);
        effects.retain(|effect| !earlier.contains(effect));
    }
    let creates = matches!(
        operation,
        ir::Operation::CreateTokens { .. }
            | ir::Operation::Keyword {
                action: ir::KeywordAction::Populate { .. },
                ..
            }
    );
    let reach = reach(scope, operation);
    record(scope, result, effects, total, one, creates);
    if let Some(instruction) = scope.performed.get_mut(&result) {
        instruction.reach = reach;
    }
}

/// What `read` finds on the record of the one move of a payment. The record
/// of the payment itself stays as it was.
pub(super) fn of_one_move(
    scope: &mut Scope,
    receipt: u32,
    operation: &ir::Operation,
    mark: Mark,
    read: impl FnOnce(&mut Scope) -> Option<Register>,
) -> Option<Register> {
    let previous = scope.performed.remove(&receipt);
    let was_mover = scope.movers.remove(&receipt);
    let was_unnamed = scope.unnamed.remove(&receipt);
    note(scope, receipt, operation, mark);
    let found = read(scope);
    scope.performed.remove(&receipt);
    if let Some(previous) = previous {
        scope.performed.insert(receipt, previous);
    }
    scope.movers.remove(&receipt);
    if was_mover {
        scope.movers.insert(receipt);
    }
    scope.unnamed.remove(&receipt);
    if was_unnamed {
        scope.unnamed.insert(receipt);
    }
    found
}

/// Note an instruction that states no result and can change the zone of an
/// object. A note changes nothing.
pub(super) fn note_unnumbered(scope: &mut Scope, operation: &ir::Operation, mark: Mark) {
    if !moves(operation) {
        return;
    }
    let mut effects = Vec::new();
    if let Some(emitted) = scope.emitter.emitted_since(mark) {
        for emitted in emitted {
            changes(emitted, &mut effects);
        }
    }
    for earlier in scope.performed.values().chain(&scope.unnumbered) {
        let earlier = current_effects(scope, earlier);
        effects.retain(|effect| !earlier.contains(effect));
    }
    scope.unnumbered.push(Instruction {
        effects,
        total: MOVED,
        one: false,
        creates: false,
        reach: reach(scope, operation),
    });
}

/// The objects that the only instruction with no result put into their new
/// zones.
pub(super) fn unnumbered_arrivals(scope: &mut Scope) -> Option<Register> {
    let [instruction] = scope.unnumbered.as_slice() else {
        return None;
    };
    let instruction = instruction.clone();
    added(
        scope,
        &instruction,
        vizier_rules::PERFORMED_ARRIVALS_CAPTURE,
    )
}

/// Note the discard of a whole hand that a payment made. A later "that many"
/// counts its cards by the result of the payment.
pub(super) fn note_paid_discard(scope: &mut Scope, result: u32, mark: Mark) {
    // An offer without a printed result has no number.
    if result == u32::MAX {
        return;
    }
    scope.performed.remove(&result);
    let Some(emitted) = scope.emitter.emitted_since(mark) else {
        return;
    };
    let mut effects = Vec::new();
    for emitted in emitted {
        changes(emitted, &mut effects);
    }
    let total = vizier_rules::DISCARDED_COUNT_CAPTURE;
    record(scope, result, effects, total, false, false);
}

/// The loop owner performs this operation apart from the instruction that it
/// was a part of.
pub(super) fn leave_out(scope: &mut Scope, operation: &Operation) {
    for instruction in scope.performed.values_mut().chain(&mut scope.unnumbered) {
        instruction.effects.retain(|effect| effect != operation);
    }
}

/// Note the move of a whole graveyard, which the shuffle after it performs.
pub(super) fn note_library_transfer(scope: &mut Scope, result: u32, mark: Mark) {
    let Some(emitted) = scope.emitter.emitted_since(mark) else {
        return;
    };
    let mut effects = Vec::new();
    for emitted in emitted {
        changes(emitted, &mut effects);
    }
    let total = vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE;
    record(scope, result, effects, total, false, false);
}

fn record(
    scope: &mut Scope,
    result: u32,
    effects: Vec<Operation>,
    total: u16,
    one: bool,
    creates: bool,
) {
    if effects.is_empty() {
        return;
    }
    scope.performed.insert(
        result,
        Instruction {
            effects,
            total,
            one,
            creates,
            reach: Reach::Permanents,
        },
    );
}

/// The operations of `operation` and of its blocks that change the game.
fn changes(operation: &Operation, found: &mut Vec<Operation>) {
    let blocks = vizier_rules::register_flow::blocks(operation);
    if blocks.is_empty() {
        if !read_only(operation) {
            found.push(operation.clone());
        }
    } else {
        for inner in blocks.into_iter().flatten() {
            changes(inner, found);
        }
    }
}

/// Whether an operation of an optional search can put no card anywhere.
fn moves_none(operation: &Operation) -> bool {
    if let Operation::ApplyAction { kind, .. } = operation {
        return matches!(
            kind,
            ActionKind::SearchRegion
                | ActionKind::ShuffleLibrary
                | ActionKind::ObjectSelection
                | ActionKind::BindLibrarySelection
        );
    }
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            ..
        }
    )
}

/// The first and the last operation of the innermost block that holds the
/// instruction. `None` if its branches or loops also change the game for
/// another instruction, or if an operation has no one place.
fn span(scope: &Scope, instruction: &Instruction, tag: u16) -> Option<(Operation, Operation)> {
    // Only a resolution keeps the totals: not a replacement effect, and not a
    // mana ability, which resolves at once (rule 605.3b).
    let resolves =
        scope.resolution != Resolution::Other || scope.spell_mode || scope.triggered_mode;
    let mana = scope.emitter.open_operations().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                ..
            }
        )
    });
    if !resolves || mana {
        return None;
    }
    let arrivals = [
        vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE,
        vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE,
    ]
    .contains(&tag)
        || tag == vizier_rules::PERFORMED_ENTRIES_CAPTURE
        || vizier_rules::performed_move_capture(tag);
    let effects = current_effects(scope, instruction);
    for level in scope.emitter.levels() {
        let mut held = 0;
        let mut ends: Option<(&Operation, &Operation)> = None;
        for operation in level {
            let mut inner = Vec::new();
            changes(operation, &mut inner);
            // A search, a choice of cards, a reveal or a shuffle puts no
            // card anywhere, so the total around them is the one of the
            // move.
            if arrivals && inner.iter().any(|effect| effects.contains(effect)) {
                inner.retain(|effect| effects.contains(effect) || !moves_none(effect));
            }
            let own = inner
                .iter()
                .filter(|effect| effects.contains(effect))
                .count();
            if own == 0 {
                continue;
            }
            if own != inner.len() {
                return None;
            }
            held += own;
            ends = Some((ends.map_or(operation, |(first, _)| first), operation));
        }
        if held == 0 {
            continue;
        }
        let (first, last) = ends?;
        let once = |end| level.iter().filter(|operation| *operation == end).count() == 1;
        return (held == effects.len() && once(first) && once(last))
            .then(|| (first.clone(), last.clone()));
    }
    None
}

/// The operations by which the instruction changes the game now: a later
/// read can have put a result-bearing form in the place of one.
fn current_effects(scope: &Scope, instruction: &Instruction) -> Vec<Operation> {
    let mut effects = instruction.effects.clone();
    for (old, new) in scope.emitter.replacements() {
        let mut before = Vec::new();
        changes(old, &mut before);
        if before.is_empty() || !before.iter().all(|effect| effects.contains(effect)) {
            continue;
        }
        effects.retain(|effect| !before.contains(effect));
        for operation in new {
            changes(operation, &mut effects);
        }
    }
    effects
}

/// Read the total before and after the instruction. The registers are the ones
/// before and after.
fn read(
    scope: &mut Scope,
    instruction: &Instruction,
    value_type: ValueType,
    tag: u16,
) -> Option<(Register, Register, Operation, Operation)> {
    let (first, last) = span(scope, instruction, tag)?;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    });
    scope.emitter.require(Capability::StateQuery);
    let before = scope.emitter.register(value_type);
    let after = scope.emitter.register(value_type);
    let load = |out| Operation::LoadCapture {
        out,
        capture_tag: tag,
    };
    scope
        .emitter
        .insert_before(&first, vec![load(before)])
        .then(|| (before, after, load(after), last))
}

/// Whether the instruction of `result` draws cards and does nothing else.
pub(super) fn draws(scope: &Scope, result: u32) -> bool {
    scope
        .performed
        .get(&result)
        .is_some_and(|instruction| instruction.total == vizier_rules::PERFORMED_DRAWS_CAPTURE)
}

/// The amount that the instruction of `result` performed. `None` is a result
/// with no amount, or an instruction whose place the program no longer shows.
pub(super) fn amount(scope: &mut Scope, result: u32) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    if instruction.total == EXCHANGED {
        return life_lost(scope, &instruction);
    }
    if instruction.total == SPELL_COUNTER {
        return countered_spell(scope, &instruction);
    }
    if instruction.total == TAKEN {
        // "Destroyed this way": each one left the battlefield, wherever a
        // replacement put it (rules 701.8a and 608.2c).
        let taken = departed(scope, result, Some(RegionKind::Battlefield))?;
        let number = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out: number,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![taken],
        });
        return Some(number);
    }
    let sets = [vizier_rules::PERFORMED_ENTRIES_CAPTURE, MOVED];
    if sets.contains(&instruction.total) {
        return None;
    }
    // "That many counters": their number, not the objects that took them.
    let total = if instruction.total == vizier_rules::PERFORMED_COUNTERED_CAPTURE {
        vizier_rules::PERFORMED_COUNTERS_PUT_CAPTURE
    } else {
        instruction.total
    };
    let (before, after, load, last) = read(scope, &instruction, ValueType::Int, total)?;
    let amount = scope.emitter.register(ValueType::Int);
    let reads = vec![
        load,
        Operation::CheckedSubtract {
            out: amount,
            left: after,
            right: before,
        },
    ];
    scope.emitter.insert_after(&last, reads).then_some(amount)
}

/// CR 701.6a and 101.2. Like the count for a stack sweep, the singleton
/// count asks the engine's counter request at the point of the action.
/// There is no intervening instruction. A prohibition gives zero, and a
/// replacement of the resulting zone change does not undo a counter.
/// Require a direct action so a bypassed conditional cannot report success.
fn countered_spell(scope: &mut Scope, instruction: &Instruction) -> Option<Register> {
    let (first, last) = span(scope, instruction, SPELL_COUNTER)?;
    let Operation::ApplyAction {
        kind: ActionKind::CounterStackObject,
        inputs,
        ..
    } = &first
    else {
        return None;
    };
    let [target] = inputs.as_slice() else {
        return None;
    };
    if first != last || !scope.bindings.spell_targets.contains(target) {
        return None;
    }
    let object = scope.emitter.register(ValueType::Object);
    let set = scope.emitter.register(ValueType::ObjectSet);
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    let reads = vec![
        Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![*target],
        },
        Operation::AsObjectSet {
            out: set,
            input: object,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::CounterableCount,
            inputs: vec![set],
        },
    ];
    scope.emitter.insert_before(&first, reads).then_some(count)
}

/// The life that the controller had before the instruction less the life
/// after it, or zero if the controller gained life.
fn life_lost(scope: &mut Scope, instruction: &Instruction) -> Option<Register> {
    let tag = vizier_rules::PERFORMED_LIFE_LOSS_CAPTURE;
    let (first, last) = span(scope, instruction, tag)?;
    let player = scope.controller();
    scope.emitter.require(Capability::StateQuery);
    let before = scope.emitter.register(ValueType::Int);
    let after = scope.emitter.register(ValueType::Int);
    let amount = scope.emitter.register(ValueType::Int);
    let life = |out| Operation::Query {
        out,
        kind: QueryKind::PlayerLifeTotal,
        inputs: vec![player],
    };
    let reads = vec![
        life(after),
        Operation::CheckedSubtractFloorZero {
            out: amount,
            left: before,
            right: after,
        },
    ];
    (scope.emitter.insert_before(&first, vec![life(before)])
        && scope.emitter.insert_after(&last, reads))
    .then_some(amount)
}

/// The number of objects that one move or discard instruction moved, when the
/// later one names the objects of that transition.
pub(super) fn count(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    // Only the actual hand arrivals of this instruction count. In particular,
    // a legal target whose move was redirected contributes nothing.
    if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Hand,
    } = objects
        && let ir::ObjectSet::Transition {
            result,
            phase: ir::ObjectPhase::After,
        } = objects.as_ref()
        && to_hand(scope, result.0)
    {
        return amount(scope, result.0);
    }
    let ir::ObjectSet::Transition { result, .. } = objects else {
        return None;
    };
    let total = scope.performed.get(&result.0)?.total;
    [
        vizier_rules::DISCARDED_COUNT_CAPTURE,
        vizier_rules::PERFORMED_LIBRARY_ARRIVALS_CAPTURE,
        vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE,
    ]
    .contains(&total)
    .then(|| amount(scope, result.0))
    .flatten()
}

/// Whether the instruction of `result` moves objects to a hand.
pub(super) fn to_hand(scope: &Scope, result: u32) -> bool {
    scope.performed.get(&result).is_some_and(|instruction| {
        instruction.total == vizier_rules::PERFORMED_HAND_ARRIVALS_CAPTURE
    })
}

/// Whether the instruction of `result` put objects onto the battlefield, and
/// with `one` set, at most one. Each such object is a permanent.
pub(super) fn entered(scope: &Scope, result: u32, one: bool) -> bool {
    scope.performed.get(&result).is_some_and(|instruction| {
        instruction.total == vizier_rules::PERFORMED_ENTRIES_CAPTURE && (instruction.one || !one)
    })
}

/// Whether this entry receipt is from token creation, rather than a move or
/// another instruction that also puts objects onto the battlefield.
pub(super) fn created(scope: &Scope, result: u32) -> bool {
    scope.performed.get(&result).is_some_and(|instruction| {
        instruction.creates && instruction.total == vizier_rules::PERFORMED_ENTRIES_CAPTURE
    })
}

/// The objects that the instruction of `result` put onto the battlefield.
pub(super) fn entries(scope: &mut Scope, result: u32) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    if instruction.total != vizier_rules::PERFORMED_ENTRIES_CAPTURE {
        return None;
    }
    let tag = vizier_rules::PERFORMED_ENTRIES_CAPTURE;
    added(scope, &instruction, tag)
}

/// The running total of `tag` as it is here: all that the resolution has done.
pub(super) fn running_total(scope: &mut Scope, tag: u16) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    out
}

/// The new objects that the zone changes of the instruction of `result` put
/// into zones other than a library (rules 400.7 and 608.2c), or those of its
/// changes from one zone. A replaced or impossible move is not in the set.
pub(super) fn arrived(
    scope: &mut Scope,
    result: u32,
    from: Option<RegionKind>,
) -> Option<Register> {
    let tag = from_tag(
        from,
        vizier_rules::PERFORMED_ARRIVALS_CAPTURE,
        vizier_rules::PERFORMED_ARRIVALS_FROM_CAPTURE,
    )?;
    moved(scope, result, tag)
}

/// The cards that the instruction of `result` put into a hand.
pub(super) fn hand_cards(scope: &mut Scope, result: u32) -> Option<Register> {
    moved(scope, result, vizier_rules::PERFORMED_HAND_CARDS_CAPTURE)
}

/// The objects that the instruction of `result` took from their zones, or
/// from one zone, as they last existed there (rule 608.2h).
pub(super) fn departed(
    scope: &mut Scope,
    result: u32,
    from: Option<RegionKind>,
) -> Option<Register> {
    let tag = from_tag(
        from,
        vizier_rules::PERFORMED_DEPARTURES_CAPTURE,
        vizier_rules::PERFORMED_DEPARTURES_FROM_CAPTURE,
    )?;
    moved(scope, result, tag)
}

/// The objects that the instruction of `result` put into one zone, as they
/// last existed in the zones that they left (rules 400.7 and 608.2h).
pub(super) fn sent(scope: &mut Scope, result: u32, to: RegionKind) -> Option<Register> {
    let tag = from_tag(
        Some(to),
        vizier_rules::PERFORMED_DEPARTURES_CAPTURE,
        vizier_rules::PERFORMED_DEPARTURES_TO_CAPTURE,
    )?;
    moved(scope, result, tag)
}

fn from_tag(from: Option<RegionKind>, all: u16, base: u16) -> Option<u16> {
    let Some(from) = from else {
        return Some(all);
    };
    let position = vizier_rules::MOVE_ORIGINS
        .iter()
        .position(|origin| *origin == from)?;
    base.checked_add(u16::try_from(position).ok()?)
}

fn moved(scope: &mut Scope, result: u32, tag: u16) -> Option<Register> {
    if !scope.movers.contains(&result) {
        return None;
    }
    let instruction = scope.performed.get(&result)?.clone();
    added(scope, &instruction, tag)
}

/// What the instruction added to the set of `tag`.
fn added(scope: &mut Scope, instruction: &Instruction, tag: u16) -> Option<Register> {
    let (before, after, load, last) = read(scope, instruction, ValueType::ObjectSet, tag)?;
    scope.emitter.require(Capability::CandidateSelection);
    let entered = scope.emitter.register(ValueType::ObjectSet);
    let reads = vec![
        load,
        Operation::SelectMatching {
            out: entered,
            objects: after,
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
            inputs: vec![before],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    scope.emitter.insert_after(&last, reads).then_some(entered)
}

/// The cards that the conjure of `result` created: those with a later event
/// than the one that was next before the instruction. Work is linear in the
/// conjured cards of the game.
pub(super) fn conjured(scope: &mut Scope, result: u32) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    if instruction.total != CONJURED {
        return None;
    }
    let (first, last) = span(scope, &instruction, instruction.total)?;
    scope.emitter.require(Capability::StateQuery);
    let mark = scope.emitter.register(ValueType::Int);
    let cards = scope.emitter.register(ValueType::ObjectSet);
    let read = Operation::Query {
        out: mark,
        kind: QueryKind::ConjureMark,
        inputs: Vec::new(),
    };
    if !scope.emitter.insert_before(&first, vec![read]) {
        return None;
    }
    let read = Operation::Query {
        out: cards,
        kind: QueryKind::ConjuredSince,
        inputs: vec![mark],
    };
    scope
        .emitter
        .insert_after(&last, vec![read])
        .then_some(cards)
}

/// The one card that the conjure of `result` created.
pub(super) fn one_conjured(scope: &mut Scope, result: u32) -> Option<Register> {
    if !scope.performed.get(&result)?.one {
        return None;
    }
    conjured(scope, result)
}

/// The set of at most one object that the instruction of `result` put onto the
/// battlefield, such as the creature that it manifested.
pub(super) fn one_entry(scope: &mut Scope, result: u32) -> Option<Register> {
    if !scope.performed.get(&result)?.one {
        return None;
    }
    entries(scope, result)
}

/// "... that had a counter put on it this way": the objects that the
/// instruction of `result` put a counter on (rule 122.1).
pub(super) fn countered(scope: &mut Scope, result: u32) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    let tag = vizier_rules::PERFORMED_COUNTERED_CAPTURE;
    if instruction.total != tag {
        return None;
    }
    added(scope, &instruction, tag)
}

/// The permanents that were dealt damage by the instruction of `result`, each
/// once. The instruction starts its own total, so what an earlier instruction
/// damaged is not in it.
pub(super) fn damaged(scope: &mut Scope, result: u32) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    if instruction.total != vizier_rules::PERFORMED_DAMAGE_CAPTURE {
        return None;
    }
    let (first, last) = span(scope, &instruction, instruction.total)?;
    let tag = vizier_rules::PERFORMED_DAMAGED_CAPTURE;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::CandidateSelection);
    let [earlier, empty, total, damaged] =
        std::array::from_fn(|_| scope.emitter.register(ValueType::ObjectSet));
    let load = |out| Operation::LoadCapture {
        out,
        capture_tag: tag,
    };
    let start = vec![
        load(earlier),
        Operation::SelectMatching {
            out: empty,
            objects: earlier,
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
            inputs: vec![earlier],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Capture {
            capture_tag: tag,
            value: empty,
        },
    ];
    // Two sources can damage one permanent; the union names it once.
    let read = vec![
        load(total),
        Operation::Select {
            out: damaged,
            selector: SelectorKind::ObjectSetUnion,
            inputs: vec![total, total],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    (scope.emitter.insert_before(&first, start) && scope.emitter.insert_after(&last, read))
        .then_some(damaged)
}

/// The players that were dealt damage by the instruction of `result`, or that
/// gained life by it, each once. The instruction starts its own set.
pub(super) fn affected_players(
    scope: &mut Scope,
    result: u32,
    set: AffectedPlayers,
) -> Option<Register> {
    let instruction = scope.performed.get(&result)?.clone();
    let (total, tag) = match set {
        AffectedPlayers::Damaged => (
            vizier_rules::PERFORMED_DAMAGE_CAPTURE,
            vizier_rules::PERFORMED_DAMAGED_PLAYERS_CAPTURE,
        ),
        AffectedPlayers::GainedLife => (
            vizier_rules::PERFORMED_LIFE_GAIN_CAPTURE,
            vizier_rules::PERFORMED_GAINERS_CAPTURE,
        ),
    };
    if instruction.total != total {
        return None;
    }
    let (first, last) = span(scope, &instruction, instruction.total)?;
    // The owners of no object are no player.
    let objects = vizier_rules::PERFORMED_DAMAGED_CAPTURE;
    for (tag, value_type) in [(objects, ValueType::ObjectSet), (tag, ValueType::PlayerSet)] {
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type,
        });
    }
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::CandidateSelection);
    let [any, none] = std::array::from_fn(|_| scope.emitter.register(ValueType::ObjectSet));
    let [nobody, players] = std::array::from_fn(|_| scope.emitter.register(ValueType::PlayerSet));
    let start = vec![
        Operation::LoadCapture {
            out: any,
            capture_tag: objects,
        },
        Operation::SelectMatching {
            out: none,
            objects: any,
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
            inputs: vec![any],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: nobody,
            selector: SelectorKind::OwnersOfObjects,
            inputs: vec![none],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Capture {
            capture_tag: tag,
            value: nobody,
        },
    ];
    let read = vec![Operation::LoadCapture {
        out: players,
        capture_tag: tag,
    }];
    (scope.emitter.insert_before(&first, start) && scope.emitter.insert_after(&last, read))
        .then_some(players)
}

/// What an instruction did to each player of a set that a later one names.
#[derive(Clone, Copy)]
pub(super) enum AffectedPlayers {
    Damaged,
    GainedLife,
}

/// Only the instruction cursor keeps the totals. An action that waits for an
/// answer resolves outside it, unless the program is a staged sequence, which
/// rebuilds every wait. So does a resolution object choice. Such a program
/// cannot read them.
pub(super) fn check(
    lowering: &mut Lowering,
    node: &ir::Program,
    program: &Program,
    (object_choice, staged_amass): (bool, bool),
) -> Lowered<()> {
    fn waits(operation: &Operation) -> bool {
        matches!(operation, Operation::ApplyAction { .. })
            && !vizier_rules::choice_prefix::completes(operation)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .flatten()
                .any(waits)
    }
    if (staged_amass
        || program
            .captures
            .iter()
            .any(|capture| vizier_rules::performed_total_capture(capture.tag)))
        && (object_choice
            || program.operations.iter().any(waits)
                && !vizier_rules::choice_prefix::staged_sequence(program))
    {
        return Err(lowering.refuse(
            "Program",
            node,
            NodeCapability::Engine("result of an instruction beside an action that waits"),
        ));
    }
    Ok(())
}

#[test]
fn performed_counter_reads_only_the_named_spell_before_the_action() {
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, false);
    scope.emitter.begin_body();
    let operation = ir::Operation::Counter {
        objects: ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        }),
        destination: ir::MovementDestination::OwnersGraveyard(ir::CardArrival {
            counters: Vec::new(),
            states: Vec::new(),
        }),
        destination_when: None,
    };
    assert_eq!(total(&scope, &operation), None);
    scope.bindings.spell_targets.insert(target);
    let mark = scope.emitter.mark();
    super::operation::apply(&mut scope, ActionKind::CounterStackObject, vec![target], 1);
    note(&mut scope, 7, &operation, mark);
    assert!(amount(&mut scope, 8).is_none());
    let count = amount(&mut scope, 7).unwrap();
    let operations = scope.emitter.open_operations().cloned().collect::<Vec<_>>();
    let [
        Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: source,
        },
        Operation::AsObjectSet { out: set, input },
        Operation::Query {
            out,
            kind: QueryKind::CounterableCount,
            inputs: members,
        },
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs,
            ..
        },
    ] = operations.as_slice()
    else {
        panic!("expected a singleton counterability query before the counter")
    };
    assert_eq!(source.as_slice(), [target]);
    assert_eq!(input, object);
    assert_eq!(members.as_slice(), [*set]);
    assert_eq!(*out, count);
    assert_eq!(inputs.as_slice(), [target]);
}
