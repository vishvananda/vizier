//! What the body of a created triggered ability names of its creator (rules
//! 603.7c and 608.2h): "that creature", which the creator targets or moved,
//! "this card", which the event of the creator moved, or "that player", whom
//! it targets. The created ability announces none of them. Its creator keeps
//! each one with the registration, and the engine hands it to the body beside
//! the values of the event. A new object is not the kept one (rule 400.7).
//!
//! Work: two walks of the created body.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, VisitorMut, Walk, WalkMut};
use vizier_rules::{
    CaptureKind, CaptureSpec, KEPT_OBJECT_CAPTURE, KEPT_PLAYER_CAPTURE, Operation, Register,
    ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, same_ir};
use super::{object_refs, objects, performed, players};

/// The slots by which the body names the kept values. No announcement has
/// them.
const OBJECT_SLOT: ir::TargetSlot = ir::TargetSlot(u16::MAX);
const PLAYER_SLOT: ir::TargetSlot = ir::TargetSlot(u16::MAX - 1);
/// The slot of a kept object that was no permanent when it was kept.
const CARD_SLOT: ir::TargetSlot = ir::TargetSlot(u16::MAX - 2);

/// An object of the creator, as the body names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    Target(u16, u16),
    /// The one object that an instruction put into its new zone.
    Arrival(u32),
    /// The card that the event of the creator moved.
    EventCard,
}

/// What the creator keeps for the body.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Held {
    object: Option<Named>,
    player: Option<(u16, u16)>,
}

/// The object that is kept for each member of a set.
#[derive(Clone, Copy)]
pub(super) struct Members(pub(super) Register);

#[derive(Default)]
struct Words {
    objects: BTreeSet<Named>,
    players: BTreeSet<(u16, u16)>,
    /// The instructions of the body itself.
    own: BTreeSet<u32>,
    creates: bool,
    source: bool,
}

impl Visitor for Words {
    fn instruction(&mut self, instruction: &ir::Instruction) -> bool {
        if let ir::Instruction::Effect { result, .. } = instruction {
            self.own.insert(result.0);
        }
        true
    }

    fn operation(&mut self, operation: &ir::Operation) -> bool {
        self.creates |= matches!(
            operation,
            ir::Operation::CreateTrigger { .. }
                | ir::Operation::CreateDelayedTrigger { .. }
                | ir::Operation::ReflexiveTrigger { .. }
        );
        true
    }

    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.source |= matches!(object, ir::ObjectRef::Source);
        self.objects.extend(named(object));
        true
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        self.objects.extend(arrival(set));
        true
    }

    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        if let ir::PlayerRef::Target { slot, index } = player {
            self.players.insert((slot.0, *index));
        }
        true
    }
}

fn named(object: &ir::ObjectRef) -> Option<Named> {
    if let ir::ObjectRef::Target { slot, index } = object {
        Some(Named::Target(slot.0, *index))
    } else if let ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    } = object
    {
        Some(Named::Arrival(result.0))
    } else if let ir::ObjectRef::EventDestination = object {
        Some(Named::EventCard)
    } else {
        None
    }
}

fn arrival(set: &ir::ObjectSet) -> Option<Named> {
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = set
    {
        Some(Named::Arrival(result.0))
    } else {
        None
    }
}

/// Name a kept value by its own slot.
struct Rename {
    held: Held,
    slot: ir::TargetSlot,
}

impl Rename {
    const fn object(&self) -> ir::ObjectRef {
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(self.slot.0),
            index: 0,
        }
    }
}

impl VisitorMut for Rename {
    fn object_ref_end(&mut self, object: &mut ir::ObjectRef) {
        let card = self.held.object == Some(Named::EventCard);
        // The kept card is in the zone to which the event moved it as long as
        // it is the same object (rule 400.7).
        let in_its_zone = card
            && matches!(object, ir::ObjectRef::Query { objects, index: 0 }
                if matches!(objects.as_ref(), ir::ObjectSet::InZone { objects, .. }
                    if same_ir(objects.as_ref(), &ir::ObjectSet::One(self.object()))));
        if in_its_zone || self.held.object.is_some() && named(object) == self.held.object {
            *object = self.object();
        }
    }

    fn object_set_end(&mut self, set: &mut ir::ObjectSet) {
        if self.held.object.is_some() && arrival(set) == self.held.object {
            *set = ir::ObjectSet::One(self.object());
        }
    }

    fn player_ref_end(&mut self, player: &mut ir::PlayerRef) {
        if let ir::PlayerRef::Target { slot, index } = player
            && self.held.player == Some((slot.0, *index))
        {
            *player = ir::PlayerRef::Target {
                slot: PLAYER_SLOT,
                index: 0,
            };
        }
    }
}

/// Whether the body of a delayed trigger names a player that its creator
/// targets, or the source beside the card of the creator's event. The
/// schedule of a step keeps one object and no player.
pub(super) fn needs_record(scope: &Scope, body: &ir::Program) -> bool {
    let mut words = Words::default();
    body.walk(&mut words);
    words.source && words.objects.contains(&Named::EventCard)
        || words
            .players
            .iter()
            .any(|(slot, index)| is_player(scope, *slot, *index))
}

fn is_player(scope: &Scope, slot: u16, index: u16) -> bool {
    scope
        .bindings
        .target(slot, index)
        .is_some_and(|target| target.register.value_type == ValueType::Player)
}

impl Held {
    /// Find what the body names of its creator, and name it by the slot of
    /// the kept value. A word that stays as it is has no value here, so its
    /// own owner refuses it.
    pub(super) fn take(
        scope: &Scope,
        event: &ir::EventSpec,
        announcement: &ir::Announcement,
        body: &mut ir::Program,
    ) -> Self {
        let mut words = Words::default();
        body.walk(&mut words);
        if words.creates {
            return Self::default();
        }
        let outer = |slot: u16| {
            announcement
                .targets
                .iter()
                .all(|declared| declared.slot.0 != slot)
        };
        // A step has no object, so the word names the event of the creator.
        let event_card = scope.resolution == Resolution::Triggered
            && matches!(event, ir::EventSpec::Turn { .. });
        let mut objects = words.objects.iter().copied().filter(|object| match object {
            Named::Target(slot, index) => {
                outer(*slot)
                    && scope
                        .bindings
                        .target(*slot, *index)
                        .is_some_and(|target| target.permanent)
            }
            Named::Arrival(result) => !words.own.contains(result),
            Named::EventCard => event_card,
        });
        let mut players = words
            .players
            .iter()
            .copied()
            .filter(|(slot, index)| outer(*slot) && is_player(scope, *slot, *index));
        let one = |found: Option<Named>, other: Option<Named>| found.filter(|_| other.is_none());
        let object = one(objects.next(), objects.next());
        let player = players.next().filter(|_| players.next().is_none());
        let held = Self { object, player };
        // Only a permanent has the numbers and the counters of one.
        let permanent = object.is_some_and(|object| match object {
            Named::Target(_, _) => true,
            Named::Arrival(result) => performed::entered(scope, result, false),
            Named::EventCard => false,
        });
        let slot = if permanent { OBJECT_SLOT } else { CARD_SLOT };
        body.walk_mut(&mut Rename { held, slot });
        held
    }

    /// Keep the values with the registration that follows. The creator can
    /// have moved no object, so an arrival is kept for each member of its set.
    pub(super) fn capture(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        operation: &ir::Operation,
    ) -> Lowered<Option<Members>> {
        if let Some((slot, index)) = self.player {
            let player = ir::PlayerRef::Target {
                slot: ir::TargetSlot(slot),
                index,
            };
            let player = players::lower_player(lowering, scope, &player)?;
            let value = objects::as_target(scope, player);
            keep(lowering, scope, operation, (KEPT_PLAYER_CAPTURE, value))?;
        }
        let target = match self.object {
            None => return Ok(None),
            Some(Named::Target(slot, index)) => scope
                .bindings
                .target(slot, index)
                .map(|target| target.register),
            Some(Named::EventCard) => Some(object_refs::lower_object(
                lowering,
                scope,
                &ir::ObjectRef::EventDestination,
            )?),
            Some(Named::Arrival(result)) => {
                // A card that went to a hand is hidden from the other players.
                if performed::to_hand(scope, result) {
                    let gap = NodeCapability::Engine("a kept card in a hidden zone");
                    return Err(lowering.refuse("Operation", operation, gap));
                }
                // The one ability acts on all of them, and a registration
                // for each would trigger more than once.
                if !performed::moved_at_most_one(scope, result) {
                    let gap = NodeCapability::Engine("several kept objects of a created trigger");
                    return Err(lowering.refuse("Operation", operation, gap));
                }
                let set = ir::ObjectSet::Transition {
                    result: ir::ResultId(result),
                    phase: ir::ObjectPhase::After,
                };
                match objects::lower_objects(lowering, scope, &set)? {
                    objects::Objects::One(object) => Some(object),
                    objects::Objects::Set(members, _) => return Ok(Some(Members(members))),
                }
            }
        };
        if let Some(target) = target {
            let value = if target.value_type == ValueType::Target {
                target
            } else {
                objects::as_target(scope, target)
            };
            keep(lowering, scope, operation, (KEPT_OBJECT_CAPTURE, value))?;
        }
        Ok(None)
    }
}

/// Keep one value with the next registration. Two abilities of one creator
/// can keep the same value, which the creator keeps once.
fn keep(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (tag, value): (u16, Register),
) -> Lowered<()> {
    if scope.emitter.keeps(tag, value) {
        return Ok(());
    }
    if !scope.emitter.capture_available(tag) {
        let gap = NodeCapability::Engine("second value of a created trigger");
        return Err(lowering.refuse("Operation", operation, gap));
    }
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value,
    });
    Ok(())
}

/// Keep this member with the registration inside the visit of its set.
pub(super) fn keep_member(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    member: Register,
) -> Lowered<()> {
    let value = objects::as_target(scope, member);
    keep(lowering, scope, operation, (KEPT_OBJECT_CAPTURE, value))
}

/// The parameter for the kept object, in the body of the created ability.
pub(super) fn object(scope: &mut Scope, slot: u16) -> Option<Register> {
    (slot == OBJECT_SLOT.0 || slot == CARD_SLOT.0).then(|| {
        *scope
            .held_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
    })
}

/// The same, if the kept object was a permanent.
pub(super) fn permanent(scope: &mut Scope, slot: u16) -> Option<Register> {
    if slot == OBJECT_SLOT.0 {
        object(scope, slot)
    } else {
        None
    }
}

/// The parameter for the kept player, in the body of the created ability.
pub(super) fn player(scope: &mut Scope, slot: u16) -> Option<Register> {
    (slot == PLAYER_SLOT.0).then(|| {
        *scope
            .held_player
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Player))
    })
}
