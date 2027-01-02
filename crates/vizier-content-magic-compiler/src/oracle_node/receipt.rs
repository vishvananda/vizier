//! What one completed instruction did, for the reflexive trigger that tests it
//! (rules 603.12, 603.12a and 608.2c).
//!
//! Each effect instruction is noted as it is lowered; a note changes nothing.
//! A reflexive trigger that names the result binds the receipt of that one
//! operation: the arrivals of a move, the cards a discard moved, the change a
//! counter proposal made or the objects a tap changes. "When you do" is that
//! the receipt is not empty. "When you discard a [filter] card this way" is
//! that the filtered receipt is not empty.
//!
//! A card that a discard put in a hidden zone has no characteristics for a
//! filter (rule 701.9c).
//!
//! Work: one note for each instruction and one receipt for each reflexive
//! trigger. Neither reads a zone or the history.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IntegerComparison, MAXIMUM_BOUNDED_ITEMS,
    ObjectPredicate, Operation, ProposalKind, QueryKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Mark;
use super::objects::{self, Objects};
use super::{move_results, sequence};

/// The note of one instruction: its one operation that does the thing.
#[derive(Debug, Clone)]
pub(super) struct Receipt {
    made: Operation,
    did: Did,
    /// The move as it was written takes at most one object. A later read can
    /// replace the move, so the fact is noted with it.
    single: bool,
    /// A move or a destruction of one object, so "that creature" as it was
    /// names one object.
    before_one: bool,
    /// The text moves what earlier choices or moves left of a set.
    remainder: bool,
    /// The description of the one token that the instruction creates.
    token: Option<Box<ir::ObjectFilter>>,
}

impl Receipt {
    /// The description of the one token that the instruction created.
    pub(super) fn token(&self) -> Option<&ir::ObjectFilter> {
        self.token.as_deref()
    }
}

#[derive(Debug, Clone, Copy)]
enum Did {
    /// The instruction cannot fail: a creation, a surveil, an amass, a
    /// connive or a shuffle of the controller's library (rules 111.1, 701.24
    /// and 701.25d).
    Always,
    /// `cards` is a move that only cards can make. `zone` is the public zone
    /// that the instruction puts the objects into. A face-up exile has its
    /// arrivals in one region.
    Move {
        cards: bool,
        zone: Option<RegionKind>,
        /// A card that the program found, such as a sought one, went into a
        /// hand. The effect still names it there.
        found_to_hand: bool,
    },
    /// `one` is a discard of one card, where "you do" has one meaning. `chosen`
    /// is a discard by the controller that is not at random. `all` is a fixed
    /// number above one, which "you do" needs in full (rule 608.2d).
    Discard {
        one: bool,
        chosen: bool,
        all: Option<i64>,
    },
    /// `removal` is the removal of one counter of one kind.
    Counters { removal: bool },
    /// `any_number` is a tap of as many as the player chose, which is done
    /// also with none.
    Tap { tapped: bool, any_number: bool },
    /// The source turns over if it can, which is read just before (rules
    /// 701.27a and 701.28a).
    Transform,
    /// The source becomes attached to another object than before.
    Attach,
    /// Only a later read of its recipients takes this.
    Damage,
    /// Only a count reads this.
    Destroy,
    /// `one` is a sacrifice of one permanent by one player, where "that
    /// creature" has one meaning.
    Sacrifice { one: bool, one_each: bool },
}

/// Lower a draw and the discard after it as their one action. A later "this
/// way" names the discard.
pub(super) fn draw_then_discard(
    scope: &mut Scope,
    rest: &[ir::Instruction],
    draw: u16,
    discard: u16,
) {
    let mark = scope.emitter.mark();
    sequence::emit_draw_then_discard(scope, draw, discard, false);
    if let Some(ir::Instruction::Effect { result, operation }) = rest.get(1) {
        note(scope, result.0, operation, mark);
    }
}

/// Why no operand holds the object that `result` names.
pub(super) fn unread(scope: &Scope, result: u32) -> &'static str {
    if let Some(why) = scope.unreported.get(&result) {
        return why;
    }
    match scope.receipts.get(&result).map(|receipt| receipt.did) {
        Some(Did::Move { zone: None, .. }) => {
            "card that a move put into a hidden zone or exiled face down"
        }
        Some(Did::Move { .. }) => "new object of a move where this instruction reads it",
        Some(Did::Discard { .. }) => "card that a discard moved, where this instruction reads it",
        Some(Did::Destroy | Did::Sacrifice { .. }) => {
            "new object of a destroyed or sacrificed permanent"
        }
        Some(Did::Always) => "one object of a creation that a reference cannot name",
        Some(
            Did::Counters { .. } | Did::Tap { .. } | Did::Transform | Did::Attach | Did::Damage,
        ) => "object of an instruction that moves nothing",
        None => "object of an instruction that records no receipt",
    }
}

/// The result register of the damage instruction of `result`. The first read
/// makes its proposal return the result. `None` when the program states no
/// single damage proposal to one recipient for that instruction.
pub(super) fn damage(scope: &mut Scope, result: u32) -> Option<Register> {
    let receipt = scope.receipts.get(&result)?;
    if !matches!(receipt.did, Did::Damage) {
        return None;
    }
    let (out, proposal) = scope.emitter.damage_result(&receipt.made)?;
    scope.receipts.get_mut(&result)?.made = proposal;
    Some(out)
}

/// The one card that this move takes to a hidden zone. No action can find it
/// there (rule 400.7), and its characteristics are those that it had as it
/// left (rule 608.2h).
fn hidden_card(scope: &Scope, operation: &ir::Operation) -> Option<Register> {
    let ir::Operation::Move {
        objects,
        destination,
        ..
    } = operation
    else {
        return None;
    };
    if public_zone(destination).is_some() {
        return None;
    }
    if let ir::ObjectSet::Selected(selected) = objects {
        return match scope.selections.get(&selected.0).copied() {
            Some((card, 1)) => Some(card),
            Some(_) | None => None,
        };
    }
    let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects else {
        return None;
    };
    let target = scope.bindings.target(slot.0, *index)?.register;
    (scope.bindings.card_targets.contains(&target)
        || scope
            .bindings
            .controller_graveyard_targets
            .contains(&target))
    .then_some(target)
}

/// Remember an announced object whose power and toughness are read as they
/// were before the move (rule 608.2h): it went to a hand, a library or exile.
/// A permanent that returns to the battlefield is a new object, which "it"
/// then names (rule 400.7j). The set of an "up to one" group departs with its
/// member, so a number about it is read before the move.
fn note_departure(scope: &mut Scope, operation: &ir::Operation, mark: Mark) {
    let ir::Operation::Move {
        objects,
        destination,
        ..
    } = operation
    else {
        return;
    };
    let kept = matches!(
        destination,
        ir::MovementDestination::OwnersHand(_)
            | ir::MovementDestination::Hand { .. }
            | ir::MovementDestination::Library { .. }
            | ir::MovementDestination::Exile { .. }
    );
    let (slot, index) = if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects {
        (slot.0, *index)
    } else if let ir::ObjectSet::Targets(slot) = objects {
        (slot.0, 0)
    } else {
        return;
    };
    let moved = if let Some(target) = scope.bindings.target(slot, index) {
        target.register
    } else if let Some(group) = scope.bindings.group(slot)
        && group.maximum == 1
    {
        let set = group.objects;
        scope.emitter.mark_departure_since(set, mark);
        set
    } else {
        return;
    };
    if kept {
        scope.hidden_departures.insert(moved.index);
    }
}

/// Note what a lowered effect instruction did. `mark` is the program position
/// before it.
pub(super) fn note(scope: &mut Scope, result: u32, operation: &ir::Operation, mark: Mark) {
    // A selection by chance is a part of its move: "exile a card at random".
    let operation = if let ir::Operation::WithSelections { action, .. } = operation
        && matches!(action.as_ref(), ir::Operation::Move { .. })
    {
        action.as_ref()
    } else {
        operation
    };
    move_results::remember(scope, result, operation);
    super::exiled_permission::note(scope, result, operation);
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(choice),
        ..
    } = operation
        && let Some(owner) = scope.searched_owners.get(&choice.0).cloned()
    {
        scope.searched_owners.insert(result, owner);
    }
    super::ability_source::note(scope, result, operation);
    if let Some(count) = scope.swept_now.take() {
        scope.swept.insert(result, count);
    }
    note_departure(scope, operation, mark);
    super::target_pair::note(scope, result, operation);
    // "Return that card to your hand": a later number about the chosen card
    // reads it as it was, also under the result of the choice.
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(choice),
        ..
    } = operation
        && let Some(card) = hidden_card(scope, operation)
    {
        scope.hidden_moves.insert(choice.0, card);
    }
    if result == u32::MAX {
        super::performed::note_unnumbered(scope, operation, mark);
        return;
    }
    super::performed::note(scope, result, operation, mark);
    scope.receipts.remove(&result);
    scope.counted.remove(&result);
    scope.sacrificed.remove(&result);
    scope.hidden_moves.remove(&result);
    elected::note(scope, result, operation, mark);
    if let Some(card) = hidden_card(scope, operation) {
        scope.hidden_moves.insert(result, card);
    }
    scope.unreported.remove(&result);
    scope.hand_results.remove(&result);
    if matches!(
        operation,
        ir::Operation::Seek { .. }
            | ir::Operation::Conjure {
                destination: ir::ConjureDestination::Hand(..),
                ..
            }
            | ir::Operation::Move {
                destination: ir::MovementDestination::OwnersHand(_)
                    | ir::MovementDestination::Hand { .. },
                ..
            }
    ) {
        scope.hand_results.insert(result);
    }
    let Some(did) = did(scope, operation) else {
        if matches!(operation, ir::Operation::Counter { .. }) {
            scope.unreported.insert(result, "card of a countered spell");
        }
        return;
    };
    let Some(emitted) = scope.emitter.emitted_since(mark) else {
        return;
    };
    // The arrivals of an earlier move can first be read here.
    let mut emitted = emitted.filter(|made| !scope.emitter.reads_earlier_batch(made));
    let made = if matches!(did, Did::Always) {
        emitted.last()
    } else {
        let first = emitted.find(|made| makes(did, made));
        first.filter(|_| !emitted.any(|made| makes(did, made)))
    };
    let Some(made) = made.cloned() else {
        if matches!(did, Did::Move { .. })
            && scope
                .emitter
                .emitted_since(mark)
                .is_some_and(|mut emitted| {
                    emitted.any(|made| {
                        matches!(
                            made,
                            Operation::ApplyAction {
                                kind: ActionKind::CounteredObjectRelocation,
                                ..
                            }
                        )
                    })
                })
        {
            // The relocation action reports no arrival.
            let why = "new object of a move that places counters";
            scope.unreported.insert(result, why);
        }
        return;
    };
    // A count of an earlier result can add reads before the mark, which
    // shows the earlier operation again. It belongs to its own instruction.
    if scope
        .receipts
        .iter()
        .any(|(earlier, noted)| scope.counted.contains_key(earlier) && noted.made == made)
    {
        return;
    }
    let single = move_results::batch_move(&made).is_some_and(|batch| batch.maximum == 1)
        || matches!(&made, Operation::ForEach { maximum: 1, .. })
            && super::emit::countered_loop(&made).is_some()
        || matches!(
            did,
            Did::Move {
                found_to_hand: true,
                ..
            }
        ) && chosen_hand_cards(&made).is_some_and(|(_, maximum)| maximum == 1)
        || super::target_pair::one_left(scope, operation)
        // "Return it": the move of one named object, or of what an earlier
        // move of one object put into a zone.
        || matches!(
            operation,
            ir::Operation::Move { objects, .. } if names_one(scope, objects)
        )
        // "That card" of a reveal that ends at its first such card.
        || matches!(
            operation,
            ir::Operation::Move { objects, .. }
                if super::card_sets::narrows_one(scope, objects)
        )
        // "Up to one target" moves at most one object.
        || matches!(
            operation,
            ir::Operation::Move { objects: ir::ObjectSet::Targets(slot), .. }
                if scope.bindings.group(slot.0).is_some_and(|group| group.maximum == 1)
        );
    let before_one = matches!(
        operation,
        ir::Operation::Move { objects, .. } | ir::Operation::Destroy { objects, .. }
            if super::performed::takes_one(scope, objects)
    );
    scope.receipts.insert(
        result,
        Receipt {
            made,
            did,
            single,
            before_one,
            remainder: matches!(operation, ir::Operation::Move { objects, .. } if is_remainder(objects)),
            token: super::token_receipt::description(operation),
        },
    );
}

/// Whether the words name at most one object.
fn names_one(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    let objects = if let ir::ObjectSet::InZone { objects, .. } = objects {
        objects.as_ref()
    } else {
        objects
    };
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    {
        return moved_at_most_one(scope, result.0);
    }
    matches!(objects, ir::ObjectSet::One(_))
}

/// "Exile the rest", or the last card of a set of which the text placed the
/// others one by one.
fn is_remainder(objects: &ir::ObjectSet) -> bool {
    let objects = if let ir::ObjectSet::InZone { objects, .. } = objects {
        objects.as_ref()
    } else {
        objects
    };
    matches!(objects, ir::ObjectSet::Difference { .. })
}

fn did(scope: &Scope, operation: &ir::Operation) -> Option<Did> {
    let you = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    let one = |amount: &ir::Expr| matches!(amount, ir::Expr::Constant(1));
    if let ir::Operation::CreateTokens {
        players, tokens, ..
    } = operation
    {
        let fixed = !tokens.is_empty()
            && tokens
                .iter()
                .all(|token| matches!(token.amount, ir::Expr::Constant(1..)));
        return (you(players) && fixed).then_some(Did::Always);
    }
    if let ir::Operation::Surveil { players, amount } = operation {
        return (you(players) && matches!(amount, ir::Expr::Constant(1..))).then_some(Did::Always);
    }
    // A player amassed, and a permanent connived, also when a step was not
    // possible (rules 701.47b and 701.50f). Connive 0 is no event.
    if let ir::Operation::Keyword { actor, action } = operation {
        if matches!(
            action,
            ir::KeywordAction::Transform {
                object: ir::ObjectRef::Source
            } | ir::KeywordAction::Convert {
                object: ir::ObjectRef::Source
            }
        ) {
            return you(actor).then_some(Did::Transform);
        }
        if matches!(action, ir::KeywordAction::Amass { .. }) {
            return you(actor).then_some(Did::Always);
        }
        // An earthbend of an illegal land does nothing (rule 608.2b). Without
        // another target the ability then does not resolve at all.
        if matches!(action, ir::KeywordAction::Earthbend { .. }) {
            return (you(actor) && scope.bindings.single_target().is_some()).then_some(Did::Always);
        }
        if matches!(
            action,
            ir::KeywordAction::Connive {
                amount: None | Some(ir::Expr::Constant(1..)),
                ..
            }
        ) {
            return Some(Did::Always);
        }
    }
    if let ir::Operation::Move {
        objects,
        destination,
        ..
    } = operation
    {
        return Some(Did::Move {
            cards: exiles_target_cards(scope, objects, destination),
            zone: public_zone(destination),
            found_to_hand: matches!(objects, ir::ObjectSet::Selected(_))
                && matches!(
                    destination,
                    ir::MovementDestination::OwnersHand(_) | ir::MovementDestination::Hand { .. }
                ),
        });
    }
    if let ir::Operation::Discard {
        players,
        amount,
        random,
    } = operation
    {
        let all = if let ir::Expr::Constant(amount @ 2..) = amount {
            Some(*amount)
        } else {
            None
        };
        return Some(Did::Discard {
            one: one(amount),
            chosen: you(players) && !*random,
            all,
        });
    }
    // The cards that an earlier instruction chose (rule 701.9a).
    if let ir::Operation::DiscardObjects {
        objects: ir::ObjectSet::Selected(choice),
    } = operation
        && let Some((_, maximum)) = scope.selections.get(&choice.0)
    {
        return Some(Did::Discard {
            one: *maximum == 1,
            chosen: true,
            all: None,
        });
    }
    // Described cards, discarded one proposal each. Only a count or a read of
    // the discarded cards takes it: "you do" has no one choice.
    if matches!(operation, ir::Operation::DiscardObjects { .. }) {
        return Some(Did::Discard {
            one: false,
            chosen: false,
            all: None,
        });
    }
    if let ir::Operation::DrawThenDiscard {
        players, discard, ..
    } = operation
    {
        return Some(Did::Discard {
            one: one(discard),
            chosen: you(players),
            all: None,
        });
    }
    if matches!(operation, ir::Operation::Destroy { .. }) {
        return Some(Did::Destroy);
    }
    // No effect stops a shuffle, and a search that finds nothing is followed
    // by one (rule 701.23b).
    if let ir::Operation::Shuffle {
        players,
        excluding: None,
    } = operation
    {
        return you(players).then_some(Did::Always);
    }
    // A sought card moves from its owner's library to that player's hand,
    // and a later "that card" names it there.
    if matches!(operation, ir::Operation::Seek { .. }) {
        return Some(Did::Move {
            cards: true,
            zone: Some(RegionKind::Hand),
            found_to_hand: false,
        });
    }
    if let ir::Operation::Sacrifice {
        players,
        objects,
        choose,
    } = operation
    {
        let one_object = match choose {
            None => matches!(objects, ir::ObjectSet::One(_)),
            Some(ir::Count::Exactly(amount) | ir::Count::AsManyAsCan(amount)) => one(amount),
            Some(
                ir::Count::UpTo(_)
                | ir::Count::AnyNumber
                | ir::Count::All
                | ir::Count::AtLeast(_)
                | ir::Count::PerPlayer { .. }
                | ir::Count::Between { .. },
            ) => false,
        };
        return Some(Did::Sacrifice {
            one: one_object && matches!(players, ir::PlayerSet::One(_)),
            one_each: one_object && choose.is_some() && matches!(players, ir::PlayerSet::All),
        });
    }
    if let ir::Operation::PutCounters { placements } = operation {
        // A choice can find no permanent, and no receipt says whether it did.
        return matches!(placements.as_slice(), [placement] if placement.selection.is_none())
            .then_some(Did::Counters { removal: false });
    }
    if let ir::Operation::RemoveCounters { removals } = operation {
        // The engine's "may" does not refuse a removal that is only partly
        // possible (rule 608.2d), so more than one counter is not read.
        let single = matches!(
            removals.as_slice(),
            [removal] if matches!(
                &removal.amount,
                ir::CounterAmount::Count(ir::Count::Exactly(amount)) if one(amount)
            )
        );
        return single.then_some(Did::Counters { removal: true });
    }
    if let ir::Operation::Attach {
        attachments: ir::ObjectSet::One(ir::ObjectRef::Source),
        ..
    } = operation
    {
        return Some(Did::Attach);
    }
    if let ir::Operation::SetTapped { tapped, objects } = operation {
        let any_number = matches!(objects, ir::ObjectSet::Selected(choice)
            if scope.any_number_choices.contains(&choice.0));
        return Some(Did::Tap {
            tapped: *tapped,
            any_number,
        });
    }
    if let ir::Operation::DealDamage { additional, .. } = operation {
        return additional.is_empty().then_some(Did::Damage);
    }
    None
}

/// A positive count of the controller's share of a one-per-player
/// sacrifice identifies a single object for "another" in that branch.
#[derive(Clone, Copy, Debug)]
pub(super) struct Share {
    pub(super) result: u32,
    pub(super) members: Option<Register>,
}

pub(super) fn tested_share(scope: &Scope, condition: &ir::Condition) -> Option<Share> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::MovedBy {
        result,
        player: ir::PlayerRef::AbilityController,
        phase: ir::ObjectPhase::Before,
    } = objects.as_ref()
    else {
        return None;
    };
    if !matches!(
        (comparison, value),
        (ir::Comparison::Greater, 0) | (ir::Comparison::GreaterOrEqual, 1)
    ) || !matches!(
        scope.receipts.get(&result.0)?.did,
        Did::Sacrifice { one_each: true, .. }
    ) {
        return None;
    }
    Some(Share {
        result: result.0,
        members: None,
    })
}

/// Whether the noted instruction of `result` is a sacrifice of one permanent
/// by one player.
pub(super) fn one_sacrificed(scope: &Scope, result: u32) -> bool {
    scope
        .receipts
        .get(&result)
        .is_some_and(|receipt| matches!(receipt.did, Did::Sacrifice { one: true, .. }))
}

/// The zone that the noted move of `result` puts its objects into, when every
/// player can see them there.
pub(super) fn destination(scope: &Scope, result: u32) -> Option<RegionKind> {
    match scope.receipts.get(&result)?.did {
        Did::Move { zone, .. } => zone,
        Did::Always
        | Did::Discard { .. }
        | Did::Counters { .. }
        | Did::Tap { .. }
        | Did::Transform
        | Did::Attach
        | Did::Damage
        | Did::Destroy
        | Did::Sacrifice { .. } => None,
    }
}

/// The zone that every player can see, which a later part of the same
/// resolution can look into for a moved object (rule 400.7j).
fn public_zone(destination: &ir::MovementDestination) -> Option<RegionKind> {
    use ir::MovementDestination as To;
    match destination {
        To::Battlefield { .. } => Some(RegionKind::Battlefield),
        To::OwnersGraveyard(_) => Some(RegionKind::Graveyard),
        To::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            ..
        } => Some(RegionKind::Exile),
        To::Exile {
            visibility: ir::ExileVisibility::FaceDown,
            ..
        }
        | To::Library { .. }
        | To::OwnersHand(_)
        | To::Hand { .. }
        | To::CommandZone(_)
        | To::Ante(_)
        | To::OwnersPlanarDeck { .. } => None,
    }
}

/// The new objects of a noted move into a public zone.
#[derive(Clone, Copy)]
pub(super) struct Arrivals {
    pub(super) set: Register,
    pub(super) zone: RegionKind,
    /// The instruction moved one object, so "that card" has one meaning.
    pub(super) one: bool,
    /// The instruction moved what was left of a set.
    pub(super) remainder: bool,
}

/// Whether an earlier instruction of this program moved its objects onto the
/// battlefield (rule 403.3).
pub(super) fn entered_battlefield(scope: &Scope, result: u32) -> bool {
    scope.receipts.get(&result).is_some_and(|receipt| {
        matches!(
            receipt.did,
            Did::Move {
                zone: Some(RegionKind::Battlefield),
                ..
            }
        )
    })
}

/// Whether the move of `result` takes at most one object, so a later move of
/// its arrivals moves at most one.
pub(super) fn moved_at_most_one(scope: &Scope, result: u32) -> bool {
    scope
        .receipts
        .get(&result)
        .is_some_and(|receipt| moves_one(scope, result, receipt))
}

/// Whether an earlier instruction moved its objects to a place that not every
/// player sees.
pub(super) fn moved_hidden(scope: &Scope, result: u32) -> bool {
    scope
        .receipts
        .get(&result)
        .is_some_and(|receipt| matches!(receipt.did, Did::Move { zone: None, .. }))
}

/// Whether an earlier instruction of this program exiled its objects face up.
pub(super) fn exiled(scope: &Scope, result: u32) -> bool {
    scope.receipts.get(&result).is_some_and(|receipt| {
        matches!(
            receipt.did,
            Did::Move {
                zone: Some(RegionKind::Exile),
                ..
            }
        )
    })
}

/// The one reader of the objects that an earlier move instruction put into a
/// public zone (rules 400.7 and 608.2c). The first read turns the noted move
/// into one that reports them. A move in a closed branch is not read.
pub(super) fn arrivals(scope: &mut Scope, result: u32) -> Option<Arrivals> {
    let receipt = scope.receipts.get(&result)?.clone();
    let Did::Move {
        zone: Some(zone), ..
    } = receipt.did
    else {
        return None;
    };
    let made = &receipt.made;
    if !(scope.emitter.in_program(made) || scope.emitter.current_block().contains(made)) {
        return None;
    }
    let one = moves_one(scope, result, &receipt);
    let (proposal, set) = scope.emitter.made_move(made)?;
    scope.receipts.get_mut(&result)?.made = proposal;
    Some(Arrivals {
        set,
        zone,
        one,
        remainder: receipt.remainder,
    })
}

/// The cards that the program found and put into a hand, which a later
/// instruction of the same resolution names as "that card" or "those cards": a
/// seek, then what happens to the sought cards. The first read turns the move
/// into one that reports them. A move in a closed branch is not read.
pub(super) fn found_arrivals(scope: &mut Scope, result: u32) -> Option<Arrivals> {
    let receipt = scope.receipts.get(&result)?.clone();
    if !matches!(
        receipt.did,
        Did::Move {
            found_to_hand: true,
            ..
        }
    ) {
        return None;
    }
    let made = &receipt.made;
    if !(scope.emitter.in_program(made) || scope.emitter.current_block().contains(made)) {
        return None;
    }
    let one = moves_one(scope, result, &receipt);
    let (proposal, set) = reported(scope, made)?;
    scope.receipts.get_mut(&result)?.made = proposal;
    Some(Arrivals {
        set,
        zone: RegionKind::Hand,
        one,
        remainder: receipt.remainder,
    })
}

/// The new objects of a noted move into a hand or a library. No action finds
/// a card there (rule 400.7); only an effect that follows its card, a
/// perpetual change, can use these.
pub(super) fn hidden_arrivals(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects
    else {
        return None;
    };
    let receipt = scope.receipts.get(&result.0)?.clone();
    if !matches!(receipt.did, Did::Move { zone: None, .. }) {
        return None;
    }
    let made = &receipt.made;
    if !(scope.emitter.in_program(made) || scope.emitter.current_block().contains(made)) {
        return None;
    }
    let (proposal, set) = reported(scope, made)?;
    scope.receipts.get_mut(&result.0)?.made = proposal;
    Some(set)
}

/// The chosen cards of a movement to a hand that proposes them one at a time,
/// and their bound. `made` is a movement to a hand of chosen cards.
fn chosen_hand_cards(made: &Operation) -> Option<(Register, u16)> {
    // The moves can be one block of simultaneous moves.
    let each = if let Operation::Simultaneous { operations, .. } = made
        && let [only] = operations.as_slice()
    {
        only
    } else {
        made
    };
    let Operation::ForEach {
        collection,
        maximum,
        operations,
        ..
    } = each
    else {
        return None;
    };
    let to_hand = operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                kind: RegionKind::Hand,
                ..
            }
        )
    });
    (to_hand && proposed_moves(operations) == Some(1)).then_some((*collection, *maximum))
}

/// The number of move proposals, when nothing else changes the game.
fn proposed_moves(operations: &[Operation]) -> Option<usize> {
    let mut moves = 0;
    for operation in operations {
        let blocks = vizier_rules::register_flow::blocks(operation);
        if matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        ) {
            moves += 1;
        } else if !blocks.is_empty() {
            for block in blocks {
                moves += proposed_moves(block)?;
            }
        } else if !super::emit::silent(operation) {
            return None;
        }
    }
    Some(moves)
}

/// Turn a noted move into one that reports its arrivals. Chosen cards can go
/// to a hand one proposal each, so that movement becomes one movement of the
/// set.
fn reported(scope: &mut Scope, made: &Operation) -> Option<(Operation, Register)> {
    let Some((cards, _)) = chosen_hand_cards(made) else {
        return scope.emitter.made_move(made);
    };
    // A card goes to its owner's hand, whichever hand is named (rule 400.3).
    let controller = scope.controller();
    scope.emitter.chosen_to_hand(made, cards, controller)
}

/// Whether the noted move of `result` takes at most one object, so "that
/// card" and "that creature" name its arrival.
fn moves_one(scope: &Scope, result: u32, receipt: &Receipt) -> bool {
    let made = &receipt.made;
    receipt.single
        || chosen_hand_cards(made).is_none()
            && match move_results::batch_move(made) {
                Some(batch) => batch.maximum == 1,
                None => {
                    scope.emitter.moves_one_object(made) || move_results::moved_one(scope, result)
                }
            }
}

/// Whether the targets are cards, so a filter on a card can read the arrivals.
/// A permanent in exile can be a token (rule 111.6).
fn exiles_target_cards(
    scope: &Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> bool {
    let ir::ObjectSet::Targets(slot) = objects else {
        return false;
    };
    matches!(
        destination,
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            ..
        }
    ) && scope
        .bindings
        .group(slot.0)
        .is_some_and(|group| scope.bindings.card_targets.contains(&group.targets))
}

/// Whether the operation discards each card of a set, one proposal each.
fn discards_each(made: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } = made {
        return matches!(
            operations.as_slice(),
            [Operation::ProposeEvent {
                kind: ProposalKind::Discard,
                ..
            }]
        );
    }
    false
}

/// Whether this emitted operation is the one that does the noted thing.
fn makes(did: Did, made: &Operation) -> bool {
    if matches!(did, Did::Move { .. }) && move_results::batch_move(made).is_some()
        // A move to the hands of the owners has no one region.
        || matches!(
            did,
            Did::Move {
                found_to_hand: true,
                ..
            } | Did::Move { zone: None, .. }
        ) && chosen_hand_cards(made).is_some()
    {
        return true;
    }
    // One object put into exile with counters (rule 122.6).
    if matches!(
        did,
        Did::Move {
            zone: Some(RegionKind::Exile),
            ..
        }
    ) && (matches!(
        made,
        Operation::ApplyAction {
            kind: ActionKind::CounteredObjectRelocation,
            ..
        }
    ) || super::emit::countered_loop(made).is_some())
    {
        return true;
    }
    if let Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } =
        made
    {
        return match did {
            Did::Move { .. } => *kind == ProposalKind::ZoneMove,
            Did::Counters { .. } => *kind == ProposalKind::CounterChange,
            Did::Tap { .. } => *kind == ProposalKind::TapState,
            Did::Destroy => *kind == ProposalKind::DestroyObjects,
            Did::Damage => *kind == ProposalKind::Damage,
            Did::Always
            | Did::Discard { .. }
            | Did::Sacrifice { .. }
            | Did::Transform
            | Did::Attach => false,
        };
    }
    if discards_each(made) {
        return matches!(did, Did::Discard { .. });
    }
    if let Operation::ApplyAction { kind, .. } = made {
        return match did {
            Did::Discard { .. } => matches!(
                kind,
                ActionKind::DiscardChosen
                    | ActionKind::DrawThenDiscardChosen
                    | ActionKind::DiscardHand
                    | ActionKind::DiscardHands
                    | ActionKind::DiscardRandom
                    | ActionKind::TargetHandDiscardByChooser
            ),
            Did::Tap { .. } => *kind == ActionKind::SetObjectTapped,
            Did::Transform => *kind == ActionKind::TransformObject,
            Did::Attach => *kind == ActionKind::AttachSourceToTarget,
            Did::Destroy => matches!(kind, ActionKind::DestroyObject | ActionKind::DestroyObjects),
            Did::Sacrifice { .. } => matches!(
                kind,
                ActionKind::BatchSacrifice | ActionKind::SimultaneousSacrifice
            ),
            Did::Always | Did::Move { .. } | Did::Counters { .. } | Did::Damage => false,
        };
    }
    false
}

/// What proves the reflexive event. A reveal tests the original admitted
/// set, even if its only member has since left the library (rule 603.12).
#[derive(Clone, Copy)]
pub(super) enum Test<'a> {
    Performed(Option<&'a ir::ObjectFilter>),
    Revealed(Register),
}

/// The result that a reflexive condition tests and how to test it.
pub(super) fn tested<'a>(scope: &Scope, condition: &'a ir::Condition) -> Option<(u32, Test<'a>)> {
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Result {
            result, index: 0, ..
        },
        filter,
    } = condition
    {
        return Some((result.0, Test::Performed(Some(filter))));
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(
        (comparison, value),
        (ir::Comparison::Greater, 0) | (ir::Comparison::GreaterOrEqual, 1)
    ) {
        return None;
    }
    if let ir::ObjectSet::Transition { result, .. } = objects.as_ref() {
        return Some((result.0, Test::Performed(None)));
    }
    if let ir::ObjectSet::Matching { objects: seen, .. } = objects.as_ref()
        && let ir::ObjectSet::Observed(result) = seen.as_ref()
    {
        let set = super::card_sets::stopped_at(scope, objects)?;
        return Some((result.0, Test::Revealed(set)));
    }
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    let ir::ObjectSet::Transition { result, .. } = objects.as_ref() else {
        return None;
    };
    Some((result.0, Test::Performed(Some(filter))))
}

/// What a bound receipt tells the reflexive trigger.
pub(super) struct Performed {
    /// The test of "when you do". `None` is a result that always happens.
    pub(super) happened: Option<Register>,
    /// The set that holds the one object the instruction acted on.
    pub(super) object: Option<Register>,
}

impl Performed {
    fn test(happened: Register) -> Self {
        Self {
            happened: Some(happened),
            object: None,
        }
    }
}

/// Bind the receipt of `result`. `reads` asks for its object too. `None` is a
/// result with no readable receipt.
pub(super) fn performed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    filter: Option<&ir::ObjectFilter>,
    reads: bool,
) -> Option<Lowered<Performed>> {
    if let Some(known) = receipted(lowering, scope, result, filter, reads) {
        return Some(known);
    }
    // Without a receipt there is no object to filter or to read.
    if filter.is_some() || reads {
        return None;
    }
    if scope.repeated_mana.is_some_and(|(id, _)| id == result) {
        let amount = *scope.paid_amounts.get(&result)?;
        return Some(Ok(when_positive(scope, amount)));
    }
    // A draw that nobody was offered as a payment happened when a card was
    // drawn: an impossible draw does nothing (rule 101.3).
    let stated = scope.emitter.depth() == 0 && !scope.optional_payment_context;
    if (stated || scope.loop_player.is_some()) && super::performed::draws(scope, result) {
        let drawn = super::performed::amount(scope, result)?;
        return Some(Ok(when_positive(scope, drawn)));
    }
    elected::performed(scope, result).map(Ok)
}

/// The test of an event that happened when `set` is not empty.
pub(super) fn when_not_empty(scope: &mut Scope, set: Register) -> Performed {
    Performed::test(not_empty(scope, set))
}

pub(super) fn when_positive(scope: &mut Scope, amount: Register) -> Performed {
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: amount,
        right: one,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
    });
    Performed::test(out)
}

/// What the noted operation of `result` itself reports.
fn receipted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    filter: Option<&ir::ObjectFilter>,
    reads: bool,
) -> Option<Lowered<Performed>> {
    // A mill or an exile of a card set keeps its own noted move.
    if scope.batch_moves.contains_key(&result) {
        return moved_test(lowering, scope, result, filter).map(|set| {
            set.map(|set| Performed {
                happened: Some(not_empty(scope, set)),
                // "The exiled card": a move that printed one card has one
                // object for the reflexive ability to read (rule 608.2h).
                object: move_results::moved_one(scope, result).then_some(set),
            })
        });
    }
    let receipt = scope.receipts.get(&result)?.clone();
    if !scope.emitter.current_block().contains(&receipt.made) {
        return None;
    }
    match receipt.did {
        Did::Always => filter.is_none().then_some(Ok(Performed {
            happened: None,
            object: None,
        })),
        Did::Destroy | Did::Damage => None,
        Did::Sacrifice { one, .. } => {
            sacrifice_performed(lowering, scope, result, one, filter, reads)
        }
        Did::Move { cards, .. } => {
            if filter.is_some() && !cards {
                return None;
            }
            let single = moves_one(scope, result, &receipt);
            let arrived = scope.emitter.made_arrivals(&receipt.made)?;
            Some(
                filtered(lowering, scope, arrived, filter).map(|set| Performed {
                    happened: Some(not_empty(scope, set)),
                    object: single.then_some(set),
                }),
            )
        }
        Did::Discard { one, chosen, all } => {
            let reads_action = discards_each(&receipt.made)
                || matches!(
                    &receipt.made,
                    Operation::ApplyAction {
                        kind: ActionKind::DiscardChosen
                            | ActionKind::DrawThenDiscardChosen
                            | ActionKind::TargetHandDiscardByChooser,
                        ..
                    }
                );
            if !chosen || !reads_action {
                return None;
            }
            discarded(lowering, scope, (one, all), filter, reads)
        }
        Did::Counters { removal } => {
            // The engine publishes a counter change only for an instruction of
            // the program itself. An accepted optional body becomes that.
            let root = scope.emitter.depth() == 0
                || (scope.emitter.depth() == 1 && scope.optional_payment_context);
            if filter.is_some() {
                return None;
            }
            // Inside an option, a removal of one counter is done when the
            // object has that counter just before (rule 608.2d).
            if !root {
                let held = holds_counter(scope, &receipt.made).filter(|_| removal)?;
                return Some(Ok(Performed::test(at_least_one(scope, held))));
            }
            let changed = scope.emitter.made_count(&receipt.made)?;
            Some(Ok(Performed::test(at_least_one(scope, changed))))
        }
        Did::Transform => {
            if filter.is_some() {
                return None;
            }
            let happened = can_transform(scope, &receipt.made)?;
            Some(Ok(Performed::test(happened)))
        }
        Did::Attach => {
            if filter.is_some() {
                return None;
            }
            let happened = becomes_attached(scope, &receipt.made)?;
            Some(Ok(Performed::test(happened)))
        }
        Did::Tap { tapped, any_number } => {
            if filter.is_some() {
                return None;
            }
            // "Tap any number of ... When you do": to tap none is to do it
            // (rule 603.12).
            if any_number {
                return Some(Ok(Performed {
                    happened: None,
                    object: None,
                }));
            }
            let changed = changes_tap(scope, &receipt.made, tapped)?;
            Some(Ok(Performed::test(at_least_one(scope, changed))))
        }
    }
}

/// "When you do" after a sacrifice is that a permanent was sacrificed. The
/// filter and the numbers read it as it last existed (rule 608.2h), which the
/// engine keeps for the latest batch.
fn sacrifice_performed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    one: bool,
    filter: Option<&ir::ObjectFilter>,
    reads: bool,
) -> Option<Lowered<Performed>> {
    let Some(filter) = filter else {
        let object = if one && reads {
            Some(counts::sacrificed_one(scope, result)?)
        } else {
            None
        };
        let counted = counts::sacrifice_count(scope, result)?;
        return Some(Ok(Performed {
            happened: Some(at_least_one(scope, counted)),
            object,
        }));
    };
    // The members of a larger batch have no one place in the program.
    if !one {
        return None;
    }
    let set = counts::sacrificed_one(scope, result)?;
    Some(
        counts::last_known(lowering, scope, set, filter).map(|matched| Performed {
            happened: Some(not_empty(scope, matched)),
            object: Some(matched),
        }),
    )
}

/// "When you do" asks what was moved, not where those cards are now (rule
/// 608.2h).
fn moved_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    filter: Option<&ir::ObjectFilter>,
) -> Option<Lowered<Register>> {
    let outer = std::mem::replace(&mut scope.past_read, true);
    let set = moved(lowering, scope, result, filter);
    scope.past_read = outer;
    set
}

fn moved(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    filter: Option<&ir::ObjectFilter>,
) -> Option<Lowered<Register>> {
    let Some(filter) = filter else {
        let selected = ir::ObjectSet::Selected(ir::ResultId(result));
        return move_results::arrivals(lowering, scope, &selected, result);
    };
    let matching = ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::Transition {
            result: ir::ResultId(result),
            phase: ir::ObjectPhase::After,
        }),
        filter: filter.clone(),
    };
    let matched = move_results::matching(lowering, scope, &matching)?;
    Some(matched.and_then(|objects| {
        if let Objects::Set(set, _) = objects {
            return Ok(set);
        }
        Err(lowering.refuse(
            "ObjectSet",
            &matching,
            NodeCapability::Engine("move arrivals of one object beneath a filter"),
        ))
    }))
}

/// The engine counts and collects the discards of the resolution, so the
/// program can have only the one instruction that discards.
fn discarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (one, all): (bool, Option<i64>),
    filter: Option<&ir::ObjectFilter>,
    reads: bool,
) -> Option<Lowered<Performed>> {
    let discards = scope
        .emitter
        .effects()
        .filter(|operation| !counts::cannot_discard(operation))
        .count();
    if discards != 1 || (!one && filter.is_none() && all.is_none()) {
        return None;
    }
    let cards = (filter.is_some() || reads).then(|| {
        load(
            scope,
            vizier_rules::DISCARDED_CARDS_CAPTURE,
            ValueType::ObjectSet,
        )
    });
    if let (Some(cards), Some(filter)) = (cards, filter) {
        return Some(
            filtered(lowering, scope, cards, Some(filter)).map(|set| Performed {
                happened: Some(not_empty(scope, set)),
                object: one.then_some(set),
            }),
        );
    }
    let count = load(scope, vizier_rules::DISCARDED_COUNT_CAPTURE, ValueType::Int);
    let happened = if let Some(all) = all {
        let all = scope.emitter.constant(all);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: count,
            right: all,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        });
        out
    } else {
        at_least_one(scope, count)
    };
    Some(Ok(Performed {
        happened: Some(happened),
        object: cards.filter(|_| one),
    }))
}

/// The set that one gathering step or loop of the program adds to: `first`, or
/// a step set when another step or loop already gathers into `first`. Two
/// instructions that share a set would make one event of both (rule 608.2c).
pub(super) fn gathered_set(scope: &mut Scope, first: u16, value_type: ValueType) -> Option<u16> {
    let steps = vizier_rules::GATHERED_STEP_CAPTURE
        ..vizier_rules::GATHERED_STEP_CAPTURE + vizier_rules::GATHERED_STEP_CAPTURES;
    let tag = std::iter::once(first)
        .chain(steps)
        .find(|tag| !scope.emitter.declares_capture(*tag))?;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    });
    Some(tag)
}

/// The refusal of a program that gathers more sets than it has names for.
pub(super) const GATHERED_SETS_SPENT: &str = "more gathered sets than one program holds";

pub(super) fn load(scope: &mut Scope, tag: u16, value_type: ValueType) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    });
    let out = scope.emitter.register(value_type);
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    out
}

/// The members that a filter on a card's characteristics accepts.
fn filtered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    filter: Option<&ir::ObjectFilter>,
) -> Lowered<Register> {
    let Some(filter) = filter else {
        return Ok(set);
    };
    let selected = move_results::card_filter(lowering, scope, filter, None)?;
    objects::select_matching(lowering, scope, set, MAXIMUM_BOUNDED_ITEMS, selected)
}

/// Whether the noted transformation turns its permanent over, read just
/// before it.
fn can_transform(scope: &mut Scope, made: &Operation) -> Option<Register> {
    let Operation::ApplyAction { inputs, .. } = made else {
        return None;
    };
    let [object] = inputs.as_slice() else {
        return None;
    };
    let object = *object;
    let mut reads = Vec::new();
    let target = if object.value_type == ValueType::Target {
        object
    } else if object.value_type == ValueType::Object {
        let target = scope.emitter.register(ValueType::Target);
        reads.push(Operation::AsTarget {
            out: target,
            input: object,
        });
        target
    } else {
        return None;
    };
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    reads.push(Operation::Query {
        out,
        kind: QueryKind::SourceCanTransform,
        inputs: vec![target],
    });
    scope.emitter.insert_before(made, reads).then_some(out)
}

/// How many counters of the removed kind the object has, read just before
/// the noted removal.
fn holds_counter(scope: &mut Scope, made: &Operation) -> Option<Register> {
    let Operation::ProposeEvent { inputs, .. } = made else {
        return None;
    };
    let [recipient, kind, _] = inputs.as_slice() else {
        return None;
    };
    if recipient.value_type != ValueType::Target {
        return None;
    }
    let inputs = vec![*recipient, *kind];
    let held = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    let read = Operation::Query {
        out: held,
        kind: QueryKind::ObjectCounterCount,
        inputs,
    };
    scope
        .emitter
        .insert_before(made, vec![read])
        .then_some(held)
}

/// Whether the noted attachment changes the host of the source: it is not
/// attached to that object just before, and it is just after.
fn becomes_attached(scope: &mut Scope, made: &Operation) -> Option<Register> {
    let Operation::ApplyAction { inputs, .. } = made else {
        return None;
    };
    let [host] = inputs.as_slice() else {
        return None;
    };
    let host = *host;
    if host.value_type != ValueType::Target {
        return None;
    }
    let source = scope.source_object()?;
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::CandidateSelection);
    let set = scope.emitter.register(ValueType::ObjectSet);
    let mut reads = vec![
        Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![host],
        },
        Operation::AsObjectSet {
            out: set,
            input: source,
        },
    ];
    let before = attached_count(scope, &mut reads, set, object);
    if !scope.emitter.insert_before(made, reads) {
        return None;
    }
    let mut reads = Vec::new();
    let after = attached_count(scope, &mut reads, set, object);
    for read in reads {
        scope.emitter.push(read);
    }
    let happened = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: happened,
        comparison: IntegerComparison::GreaterThan,
        left: after,
        right: before,
    });
    Some(happened)
}

/// How many members of `set` are attached to `host`.
fn attached_count(
    scope: &mut Scope,
    reads: &mut Vec<Operation>,
    set: Register,
    host: Register,
) -> Register {
    let attached = scope.emitter.register(ValueType::ObjectSet);
    reads.push(Operation::SelectMatching {
        out: attached,
        objects: set,
        predicate: ObjectPredicate::AttachedTo(Box::new(ObjectPredicate::SameObject(0))),
        inputs: vec![host],
        maximum: 1,
    });
    let count = scope.emitter.register(ValueType::Int);
    reads.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![attached],
    });
    count
}

/// How many objects the noted tap or untap changes, read just before it. No
/// replacement changes which permanents become tapped.
fn changes_tap(scope: &mut Scope, made: &Operation, tapped: bool) -> Option<Register> {
    let (mut reads, turned) = turned_by_tap(scope, made, tapped)?;
    let count = scope.emitter.register(ValueType::Int);
    reads.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![turned],
    });
    scope.emitter.insert_before(made, reads).then_some(count)
}

/// The permanents that the tap or untap of `made` turns, and the reads that
/// select them. The reads belong before the proposal.
fn turned_by_tap(
    scope: &mut Scope,
    made: &Operation,
    tapped: bool,
) -> Option<(Vec<Operation>, Register)> {
    let (Operation::ProposeEvent { inputs, .. } | Operation::ApplyAction { inputs, .. }) = made
    else {
        return None;
    };
    let [changed, _] = inputs.as_slice() else {
        return None;
    };
    let changed = *changed;
    let mut reads = Vec::new();
    let set = if changed.value_type == ValueType::ObjectSet {
        changed
    } else {
        let object = if changed.value_type == ValueType::Target {
            let object = scope.emitter.register(ValueType::Object);
            scope.emitter.require(Capability::StateQuery);
            reads.push(Operation::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![changed],
            });
            object
        } else if changed.value_type == ValueType::Object {
            changed
        } else {
            return None;
        };
        let set = scope.emitter.register(ValueType::ObjectSet);
        reads.push(Operation::AsObjectSet {
            out: set,
            input: object,
        });
        set
    };
    let battlefield = scope.emitter.register(ValueType::Region);
    scope.emitter.require(Capability::RegionQuery);
    reads.push(Operation::ResolveRegion {
        out: battlefield,
        kind: RegionKind::Battlefield,
        owner: None,
    });
    let present = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    reads.push(Operation::Select {
        out: present,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![set, battlefield],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let turned = scope.emitter.register(ValueType::ObjectSet);
    reads.push(Operation::SelectMatching {
        out: turned,
        objects: present,
        predicate: if tapped {
            ObjectPredicate::Not(Box::new(ObjectPredicate::Tapped))
        } else {
            ObjectPredicate::Tapped
        },
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Some((reads, turned))
}

pub(super) fn not_empty(scope: &mut Scope, set: Register) -> Register {
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![set],
    });
    at_least_one(scope, count)
}

fn at_least_one(scope: &mut Scope, count: Register) -> Register {
    let one = scope.emitter.constant(1);
    let happened = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: happened,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: count,
        right: one,
    });
    happened
}

#[path = "receipt_elected.rs"]
pub(super) mod elected;

#[path = "receipt_count.rs"]
mod counts;
pub(super) use counts::{
    Counted, before_one, cannot_discard, count, departed, discarded_one, graveyard_set, keep_moved,
    members, sacrifice_matches, tapped_set, turned_set,
};

#[test]
fn only_a_positive_share_of_one_sacrifice_per_player_binds_an_object() {
    use serde_json::{from_value, json};

    let scope_for = |amount: u32| {
        let operation: ir::Operation = from_value(json!({
            "kind": "Sacrifice", "args": {
                "players": {"kind": "All"},
                "objects": {"kind": "Zone", "args": {
                    "scope": {"Shared": "Battlefield"},
                    "kind": "Permanent",
                    "filter": {"kind": "CardType", "args": "Creature"}
                }},
                "choose": {"AsManyAsCan": {"kind": "Constant", "args": amount}}
            }
        }))
        .unwrap();
        let mut scope = Scope::default();
        let chosen = scope.emitter.register(ValueType::ObjectSet);
        let mark = scope.emitter.mark();
        super::operation::apply(
            &mut scope,
            ActionKind::BatchSacrifice,
            vec![chosen],
            MAXIMUM_BOUNDED_ITEMS,
        );
        note(&mut scope, 3, &operation, mark);
        scope
    };
    let condition = |result: u32, comparison: &str, number: u32| -> ir::Condition {
        from_value(json!({
            "kind": "Compare", "args": {
                "left": {"kind": "CountObjects", "args": {"kind": "MovedBy", "args": {
                    "result": result, "phase": "Before", "player": {"kind": "AbilityController"}
                }}},
                "test": {"kind": "Compare", "args": {
                    "comparison": comparison,
                    "value": {"kind": "Constant", "args": number}
                }}
            }
        }))
        .unwrap()
    };
    let scope = scope_for(1);
    let positive = condition(3, "Greater", 0);
    assert_eq!(tested_share(&scope, &positive).unwrap().result, 3);
    assert!(tested_share(&scope, &condition(3, "GreaterOrEqual", 1)).is_some());
    assert!(tested_share(&scope, &condition(3, "GreaterOrEqual", 0)).is_none());
    assert!(tested_share(&scope, &condition(2, "Greater", 0)).is_none());
    assert!(tested_share(&scope_for(2), &positive).is_none());

    // The branch reads the same set as the guard, before asking for its
    // sole member's new incarnation in the graveyard.
    let mut scope = scope;
    scope
        .participation
        .gathered(3, vizier_rules::GATHERED_PLAYERS_CAPTURE);
    scope.sacrifice_share = tested_share(&scope, &positive);
    let mut lowering = Lowering::default();
    super::flow::lower_condition(&mut lowering, &mut scope, &positive).unwrap();
    let own = scope.sacrifice_share.unwrap().members.unwrap();
    let difference = |result: u32| ir::ObjectSet::Difference {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }),
        excluding: Box::new(ir::ObjectSet::One(ir::ObjectRef::Recorded {
            result: ir::ResultId(result),
            by: None,
        })),
    };
    assert!(objects::lower_objects(&mut lowering, &mut scope, &difference(3)).is_ok());
    assert!(objects::lower_objects(&mut lowering, &mut scope, &difference(2)).is_err());
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Query { kind: QueryKind::SoleObject, inputs, .. } if inputs.as_slice() == [own]
    )));
}
