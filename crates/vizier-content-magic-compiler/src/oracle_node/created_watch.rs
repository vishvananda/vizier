//! A resolving spell or ability creates a triggered ability (rule 603.7).
//!
//! The ordinary triggered-ability owners lower the event and the body, so the
//! created ability watches and resolves as a printed one does. It becomes a
//! linked child of the creating ability. The engine arms it until the
//! creation's duration ends, once or for each event.
//!
//! Spell casts, zone changes, damage, declarations of attackers and
//! blockers, taps and untaps, life changes and steps are admitted: the engine
//! offers a created watcher no other event. A zone change is one of filtered
//! objects, or the departure of the source or of one announced permanent
//! ("when that creature dies").
//! Damage is a watch of the general damage observer, or the combat damage of
//! the controller's creatures, and can name one announced permanent as the
//! dealer or the damaged one. An attack can name one announced permanent as
//! the attacker. The creation records a named permanent, so the watcher sees
//! only the incarnation it names (rules 400.7 and 603.7c). A
//! departure body reads it as the event's object. A damage-dealer watch
//! binds that same incarnation as its event dealer. Damage by any member of a set
//! arms one watcher for each member.
//!
//! A delayed trigger that waits for an event is the same watcher, which
//! fires once (rule 603.7b).
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use oracle_ir_grammar::model::visit::{Visitor, VisitorMut, Walk, WalkMut};
use vizier_content_magic::DamageRecorded;
use vizier_rules::{
    ActionKind, Capability, DurationKind, DurationPlayer, DurationStep, IterationAuthority,
    Operation, Register, ValueType,
};

use super::watched_player::{self, WatchedPlayer};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused, same_ir};
use crate::oracle_node::frame::{self, NodeAbility, NodeTriggered};
use crate::oracle_node::{
    damage_results, event_stack_object, flow, group, group_trigger, held_target, objects, performed,
};
use crate::{
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSubject,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body,
        once,
        intervening_if,
    } = operation
    else {
        return Err(refuse(lowering, operation, "created trigger subscription"));
    };
    if announcement.modes.is_some() {
        return Err(refuse(lowering, operation, "modal created trigger"));
    }
    let mut event = (**event).clone();
    let player = watched_player::take(&mut event);
    let Some(until) = duration_kind(duration).or_else(|| player.as_ref()?.duration(duration))
    else {
        return Err(refuse(lowering, operation, "created trigger duration"));
    };
    let creation = Creation {
        event,
        player,
        intervening_if: intervening_if.clone(),
        until,
        announcement: announcement.clone(),
        body: body.clone(),
        once: *once,
    };
    create(lowering, scope, operation, creation)
}

/// A delayed trigger that waits for an event, not only for a step: it fires
/// the next time, and ends with its stated duration (rules 603.7b and
/// 603.7c).
pub(in crate::oracle_node) fn waiting(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires,
        intervening_if,
        body,
    } = operation
    else {
        return Err(refuse(
            lowering,
            operation,
            "delayed trigger that waits for an event",
        ));
    };
    let until = match expires {
        None => DurationKind::Permanent,
        Some(duration) => match duration_kind(duration) {
            Some(until) => until,
            None => return Err(refuse(lowering, operation, "created trigger duration")),
        },
    };
    // In the body of a trigger's delayed trigger, an event word can name an
    // object of either event.
    if scope.resolution == Resolution::Triggered
        && !matches!(event.as_ref(), ir::EventSpec::Turn { .. })
        && reads_an_event(body)
    {
        return Err(refuse(
            lowering,
            operation,
            "delayed trigger body that reads an event of its creator",
        ));
    }
    let mut event = (**event).clone();
    let player = watched_player::take(&mut event);
    let creation = Creation {
        event,
        player,
        intervening_if: intervening_if.clone(),
        until,
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: body.clone(),
        once: true,
    };
    create(lowering, scope, operation, creation)
}

/// What one instruction says about the watcher that it creates.
struct Creation {
    event: ir::EventSpec,
    /// The player of the creator whose acts the event names.
    player: Option<WatchedPlayer>,
    intervening_if: Option<ir::Condition>,
    until: DurationKind,
    announcement: ir::Announcement,
    body: ir::Program,
    once: bool,
}

#[derive(Default)]
struct EventWords(bool);

impl Visitor for EventWords {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.0 |= matches!(
            object,
            ir::ObjectRef::EventSubject | ir::ObjectRef::EventDestination
        );
        true
    }
}

fn reads_an_event(body: &ir::Program) -> bool {
    let mut words = EventWords::default();
    body.walk(&mut words);
    words.0
}

fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    creation: Creation,
) -> Lowered<()> {
    let Creation {
        mut event,
        player,
        mut intervening_if,
        until,
        announcement,
        mut body,
        once,
    } = creation;
    // A spell has no source that could stay tapped.
    if until == DurationKind::WhileSourceRemainsTapped && scope.resolution == Resolution::Spell {
        return Err(refuse(lowering, operation, "created trigger duration"));
    }
    // The engine ends such a duration with the combat phase. Outside combat
    // the turn can have none left, and the watcher would not end. Only an
    // attack trigger is known to resolve in combat (rule 508.1m).
    if until == DurationKind::UntilEndOfCombat && !lowering.attack_trigger {
        return Err(refuse(
            lowering,
            operation,
            "created trigger until end of combat outside an attack trigger",
        ));
    }
    join_damage_recipients(&mut event);
    let release = Release::take(scope, &mut event);
    // The two events store different values.
    if release.is_some() && reads_an_event(&body) {
        return Err(refuse(
            lowering,
            operation,
            "event value of an ability with two events",
        ));
    }
    let departure = watches_departures(&event);
    let departed = take_watched_object(&mut event);
    let damaged = take_damage_object(&mut event);
    let attacker = take_attacker(&mut event);
    let blocker = take_block_object(&mut event);
    let dealers = take_dealer_set(&mut event, scope);
    let marked = take_damaged_set(&mut event);
    let named = departed
        .map(|departed| departed.object)
        .or_else(|| damaged.map(|(object, _)| object))
        .or(attacker)
        .or(blocker);
    let damage = matches!(event, ir::EventSpec::Damage(_));
    let many = dealers.is_some() || marked.is_some();
    let one_object = named.is_some() || many;
    // Damage moves no permanent before the resolution ends, so a watcher of
    // departures can follow it as a watcher of one object does (rule 704.3).
    let keeps = one_object || departure || release.is_some();
    let unchanged = check_creation(lowering, scope, operation, keeps, damage)?;
    let apart = scope.bindings.announces()
        && !scope.emitter.has_no_captures()
        && scope.bindings.single_target().is_none();
    // A watcher that fires once stands for the whole set (rule 603.7b).
    if once && many {
        return Err(refuse(
            lowering,
            operation,
            "one trigger for a set of objects",
        ));
    }
    let fixed = match named {
        Some(Watched::Target(slot, index)) => {
            let Some(target) = recorded_target(scope, slot, index) else {
                return Err(refuse(
                    lowering,
                    operation,
                    "created trigger watched object",
                ));
            };
            // A target that the created ability announces is its own.
            if (departed.is_some() || blocker.is_some())
                && announcement
                    .targets
                    .iter()
                    .all(|declared| declared.slot.0 != slot)
            {
                let mut subject = AsEventSubject { slot, index };
                body.walk_mut(&mut subject);
                if let Some(clause) = &mut intervening_if {
                    clause.walk_mut(&mut subject);
                }
            }
            if matches!(
                damaged,
                Some((Watched::Target(_, _), DamageRecorded::Dealer))
            ) && announcement
                .targets
                .iter()
                .all(|declared| declared.slot.0 != slot)
            {
                name_dealer(lowering, operation, &mut body, (slot, index))?;
            }
            Some(target)
        }
        Some(Watched::Source) => Some(recorded_source(lowering, scope, operation)?),
        None => None,
    };

    if let Some(player) = &player {
        player.bind(&mut body);
    }
    let held = held_target::Held::take(scope, &event, &announcement, &mut body);

    // A clause about the object that departs joins the words about it. The
    // stand-in of the event must then add no word of its own.
    let described = departed.is_some_and(|departed| departed.alone)
        && intervening_if.as_ref().is_some_and(describes_event_object);
    if described {
        describe_by_clause(&mut event);
    }
    let printed = ir::Ability::Triggered {
        event,
        intervening_if,
        limits: ir::TriggerLimits::default(),
        announcement,
        body,
        resolution_exception: None,
    };
    let kept = crate::oracle_node::kept_number::keep(lowering, scope, &printed)?;
    // The created ability is not an object's ability, so the creator's zones
    // do not restrict what it observes.
    let zones = lowering.zones.take();
    let outer = std::mem::replace(&mut lowering.created_ability, true);
    let outer_kept = std::mem::replace(&mut lowering.kept_number, kept);
    let created = frame::lower_ability(lowering, &printed);
    lowering.kept_number = outer_kept;
    lowering.created_ability = outer;
    lowering.zones = zones;
    let NodeAbility::Triggered(mut watcher) = created? else {
        return Err(refuse(lowering, operation, "created trigger body ability"));
    };
    if let Some(release) = release {
        release.complete(&mut watcher.trigger.spec);
    }
    check_watcher(lowering, operation, &watcher, release)?;
    // The engine tests the clause after it used up a watcher that fires once.
    // One object leaves the battlefield only once, so no later event of its
    // watcher is lost (rules 400.7 and 603.4).
    if once
        && departed.is_none()
        && (watcher.condition.is_some() || watcher.trigger.spec.intervening_condition.is_some())
    {
        return Err(refuse(
            lowering,
            operation,
            "created trigger event condition",
        ));
    }
    if apart && follows_kept_target(scope) {
        return Err(refuse(
            lowering,
            operation,
            "a created trigger after one that keeps a target",
        ));
    }
    let visited = held.capture(lowering, scope, operation)?;
    let player = player
        .map(|player| player.capture(lowering, scope, operation))
        .transpose()?;
    // Nothing removes a once watcher of most events.
    if once
        && !matches!(
            watcher.trigger.spec.event,
            TriggerEventKind::ZoneChange
                | TriggerEventKind::SpellCast
                | TriggerEventKind::StepOrPhase
                | TriggerEventKind::AttackersDeclared
                | TriggerEventKind::AbilityActivated
                | TriggerEventKind::BecomesUntapped
        )
    {
        return Err(refuse(lowering, operation, "created trigger event"));
    }
    let named_objects = fixed.is_some() || many;
    check_timing(
        lowering,
        scope,
        operation,
        &watcher,
        named_objects,
        unchanged,
    )?;
    if described && watcher.trigger.spec.object_filter.is_none() {
        return Err(refuse(
            lowering,
            operation,
            "created trigger event condition",
        ));
    }
    if !described && departed.is_some_and(|departed| departed.alone) {
        // The record names the object, whatever it is when it leaves.
        watcher.trigger.spec.object_filter = None;
    }
    let recorded = damaged
        .map(|(_, recorded)| recorded)
        .or_else(|| dealers.is_some().then_some(DamageRecorded::Dealer));
    if let Some(recorded) = recorded {
        let TriggerSubject::MatchingDamage(watch) = &mut watcher.trigger.spec.subject else {
            return Err(refuse(
                lowering,
                operation,
                "created trigger watched object",
            ));
        };
        watch.recorded = recorded;
    }

    let role = if once {
        vizier_content_magic::CREATED_NEXT_LINK_ROLE
    } else {
        vizier_content_magic::CREATED_WATCH_LINK_ROLE
    };
    let part = group::part(
        NodeAbility::Triggered(watcher),
        group::PartRole::CreatedWatch(role),
    );
    let second = group::share(&mut scope.scheduled, part)
        .map_err(|()| refuse(lowering, operation, "second created ability"))?;
    let payload = Payload::of(second, apart);
    // The subject of the registration is the object it watches. A watcher of
    // any object is given its controller, which names none.
    let subject = if let Some(set) = dealers {
        Recorded::Each(lowering.field("set", |lowering| {
            objects::counted_set(lowering, scope, &set)
        })?)
    } else if let Some(result) = marked {
        let Some(members) = performed::damaged(scope, result) else {
            return Err(refuse(
                lowering,
                operation,
                "created trigger watched object",
            ));
        };
        Recorded::Each(members)
    } else if let Some(recorded) = fixed {
        recorded
    } else {
        // The player whose acts it watches, if the creation recorded one.
        Recorded::One(player.unwrap_or_else(|| {
            let controller = scope.controller();
            objects::as_target(scope, controller)
        }))
    };
    let Some(held_target::Members(members)) = visited else {
        arm(scope, subject, until, payload);
        return Ok(());
    };
    // One watcher for each object that the creator moved. With none, its body
    // would have no object to act on.
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    held_target::keep_member(lowering, scope, operation, item)?;
    arm(scope, subject, until, payload);
    visit(scope, members, item);
    Ok(())
}

/// Close the block that visits each member.
fn visit(scope: &mut Scope, members: Register, item: Register) {
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: members,
        item,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

/// Whether an earlier creation kept a target. If that target is illegal, this
/// creation would stop too.
fn follows_kept_target(scope: &Scope) -> bool {
    [
        vizier_rules::KEPT_OBJECT_CAPTURE,
        vizier_rules::KEPT_PLAYER_CAPTURE,
    ]
    .into_iter()
    .any(|tag| !scope.emitter.capture_available(tag))
}

/// Arm the payload for the one object or for each member of the set.
fn arm(scope: &mut Scope, subject: Recorded, until: DurationKind, payload: Payload) {
    match subject {
        Recorded::One(subject) => register(scope, subject, until, payload),
        Recorded::Each(members) => register_each(scope, members, until, payload),
    }
}

/// Read the watched dealer in the body as the dealer of the event. The
/// matching damage watcher retains it as an event operand, not as a target of
/// this newly created ability.
fn name_dealer(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    body: &mut ir::Program,
    (slot, index): (u16, u16),
) -> Lowered<()> {
    let mut uses = UsesTarget {
        slot,
        index,
        found: false,
    };
    body.walk(&mut uses);
    if !uses.found {
        return Ok(());
    }
    let mut nested = NestedTrigger(false);
    body.walk(&mut nested);
    if nested.0 {
        return Err(refuse(
            lowering,
            operation,
            "created damage body with nested trigger bindings",
        ));
    }
    body.walk_mut(&mut AsDamageDealer { slot, index });
    Ok(())
}

/// The permanent of the creator that a watcher records.
#[derive(Clone, Copy)]
enum Recorded {
    One(Register),
    /// Each member of a set, such as the legal ones of an "up to one" group.
    /// With none, there is no object that a watcher could observe.
    Each(Register),
}

fn recorded_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<Recorded> {
    // A spell is its own source, which no permanent is.
    let source = (scope.resolution != Resolution::Spell)
        .then(|| scope.source_object())
        .flatten();
    match source {
        Some(source) => Ok(Recorded::One(objects::as_target(scope, source))),
        None => Err(refuse(
            lowering,
            operation,
            "created trigger watched object",
        )),
    }
}

fn recorded_target(scope: &Scope, slot: u16, index: u16) -> Option<Recorded> {
    if let Some(target) = scope.bindings.target(slot, index) {
        return target.permanent.then_some(Recorded::One(target.register));
    }
    scope
        .bindings
        .group(slot)
        .filter(|group| group.permanent && group.maximum == 1 && index == 0)
        .map(|group| Recorded::Each(group.objects))
}

/// The payload that a creating action arms.
#[derive(Clone, Copy)]
enum Payload {
    First,
    /// The first one, of a creator whose earlier instructions kept values of
    /// targets. The creation takes only what it kept itself.
    Apart,
    Second,
}

impl Payload {
    /// An illegal target of an earlier instruction stops no later creation.
    const fn of(second: bool, apart: bool) -> Self {
        if second {
            Self::Second
        } else if apart {
            Self::Apart
        } else {
            Self::First
        }
    }
}

/// One watcher for each member of a set, each with its own record: "whenever
/// any of those creatures" triggers once for each of them (rule 603.2c), and
/// a member that left is a new object (rule 400.7).
fn register_each(scope: &mut Scope, members: Register, until: DurationKind, payload: Payload) {
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let subject = objects::as_target(scope, item);
    register(scope, subject, until, payload);
    visit(scope, members, item);
}

/// Arm the created ability for `subject`. A creation that takes no value of
/// another instruction has the index of its payload as a further operand.
fn register(scope: &mut Scope, subject: Register, until: DurationKind, payload: Payload) {
    let ability = scope.ability();
    let length = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: length,
        value: until,
    });
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CreateDelayedTriggeredAbility,
    ));
    let mut inputs = vec![ability, subject, length];
    match payload {
        Payload::First => {}
        Payload::Apart => inputs.push(scope.emitter.constant(0)),
        Payload::Second => inputs.push(scope.emitter.constant(1)),
    }
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateDelayedTriggeredAbility,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    });
}

/// "When this creature becomes untapped or you lose control of this creature",
/// and the same with "leaves the battlefield": one ability that fires for the
/// first of two events of its source (rule 603.7b).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Release {
    /// The engine compares who controls the source, also as it departs.
    Control,
    Departure,
}

impl Release {
    /// Leaves in `event` only the one that the lowering of events reads.
    fn take(scope: &Scope, event: &mut ir::EventSpec) -> Option<Self> {
        // A spell is its own source, which no permanent is.
        if scope.resolution == Resolution::Spell {
            return None;
        }
        let ir::EventSpec::AnyOf(events) = &*event else {
            return None;
        };
        let [first, second] = events.as_slice() else {
            return None;
        };
        let of_source = |event: &ir::EventSpec, wanted: ir::ObjectEvent| {
            matches!(event, ir::EventSpec::Object {
                event,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            } if *event == wanted)
        };
        let untaps = |event: &ir::EventSpec| of_source(event, ir::ObjectEvent::BecomesUntapped);
        let (untap, other) = if untaps(first) {
            (first, second)
        } else if untaps(second) {
            (second, first)
        } else {
            return None;
        };
        let (release, kept) = if of_source(other, ir::ObjectEvent::LeavesBattlefield) {
            (Self::Departure, other)
        } else if crate::oracle_node::trigger::created_control_loss_source(other) {
            (Self::Control, untap)
        } else {
            return None;
        };
        let kept = kept.clone();
        *event = kept;
        Some(release)
    }

    /// Add the event that `take` removed.
    fn complete(self, spec: &mut crate::TriggerSpec) {
        spec.additional_events.push(match self {
            Self::Control => TriggerEventKind::ControllerChanged,
            Self::Departure => TriggerEventKind::BecomesUntapped,
        });
    }
}

/// Each limit here is a limit of the engine's created triggers.
fn refuse(lowering: &mut Lowering, operation: &ir::Operation, gap: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}

/// The one object of the creator that an event names.
#[derive(Clone, Copy)]
enum Watched {
    Source,
    Target(u16, u16),
}

#[derive(Clone, Copy)]
struct Departed {
    object: Watched,
    /// The event states nothing about the object but its identity.
    alone: bool,
}

/// Whether the event is a permanent that leaves the battlefield.
fn watches_departures(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            ..
        } | ir::EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            ..
        }
    )
}

/// The object of the creator that a filter names, when it names only one.
fn watched(filter: &ir::ObjectFilter) -> Option<Watched> {
    if let ir::ObjectFilter::SameObject(ir::ObjectRef::Source) = filter {
        Some(Watched::Source)
    } else if let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }) = filter {
        Some(Watched::Target(slot.0, *index))
    } else {
        None
    }
}

/// "A creature dealt damage this way dies": drop the damage from the words
/// about the object, and return the instruction that dealt it. The creation
/// records each damaged object (rule 603.7c).
fn take_damaged_set(event: &mut ir::EventSpec) -> Option<u32> {
    let ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    } = event
    else {
        return None;
    };
    let (result, rest) = damage_results::dealt(objects)?;
    *objects = rest;
    Some(result)
}

/// Replace the object that a departure names with any creature, and return
/// which it is. The printed event owners have no filter for a particular
/// object; the creation records it instead. Other words about the object,
/// such as "under your control", stay.
fn take_watched_object(event: &mut ir::EventSpec) -> Option<Departed> {
    let objects = if let ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    } = event
    {
        objects
    } else if let ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects,
    } = event
    {
        objects
    } else {
        return None;
    };
    if let Some(object) = watched(objects) {
        *objects = ir::ObjectFilter::CardType(CardType::Creature);
        return Some(Departed {
            object,
            alone: true,
        });
    }
    let ir::ObjectFilter::AllOf(parts) = objects else {
        return None;
    };
    let (position, object) = parts
        .iter()
        .enumerate()
        .find_map(|(position, part)| watched(part).map(|object| (position, object)))?;
    parts[position] = ir::ObjectFilter::CardType(CardType::Creature);
    Some(Departed {
        object,
        alone: false,
    })
}

/// Whether a clause says something about the object of the event, as in "if
/// it had a counter on it". The observer reads it as a word about the object
/// that departs (rule 603.10a).
fn describes_event_object(clause: &ir::Condition) -> bool {
    matches!(
        flow::polarity(clause).0,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            ..
        }
    )
}

/// The departure of any permanent. The creation records which one.
fn describe_by_clause(event: &mut ir::EventSpec) {
    if let ir::EventSpec::ZoneChange { objects, .. } | ir::EventSpec::Object { objects, .. } = event
    {
        *objects = ir::ObjectFilter::Any;
    }
}

/// Replace the one creature whose attack an event names with any creature,
/// and return which it is. The creation records it, as for a departure
/// (rule 603.7c).
fn take_attacker(event: &mut ir::EventSpec) -> Option<Watched> {
    let ir::EventSpec::Attack { attackers, .. } = event else {
        return None;
    };
    let object = watched(attackers)?;
    *attackers = ir::ObjectFilter::CardType(CardType::Creature);
    Some(object)
}

/// "Whenever that creature blocks" or "becomes blocked": replace the one
/// permanent that the event names with any creature, and return which it is.
/// The creation records it, and the observer of blocks hands the watcher only
/// that permanent (rules 509.3a, 509.3c and 603.7c).
fn take_block_object(event: &mut ir::EventSpec) -> Option<Watched> {
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::Blocks | ir::ObjectEvent::BecomesBlocked,
        objects,
    } = event
    else {
        return None;
    };
    let object = watched(objects)?;
    *objects = ir::ObjectFilter::CardType(CardType::Creature);
    Some(object)
}

/// "Deals combat damage to a player or planeswalker": two damage events that
/// differ only in that one names permanents and the other players are one
/// event with both kinds of recipient. Each damaged recipient is in only one
/// of them, so the watcher triggers as often (rule 603.2c).
fn join_damage_recipients(event: &mut ir::EventSpec) {
    let ir::EventSpec::AnyOf(events) = event else {
        return;
    };
    let [ir::EventSpec::Damage(first), ir::EventSpec::Damage(second)] = events.as_slice() else {
        return;
    };
    let (ir::DamageRecipients::Objects(objects), ir::DamageRecipients::Players(players)) =
        (&first.recipients, &second.recipients)
    else {
        return;
    };
    let mut alike = first.clone();
    alike.recipients = second.recipients.clone();
    if !same_ir(&alike, second) {
        return;
    }
    let recipients = ir::DamageRecipients::ObjectsAndPlayers {
        objects: objects.clone(),
        players: players.clone(),
    };
    let mut joined = first.clone();
    joined.recipients = recipients;
    *event = ir::EventSpec::Damage(joined);
}

/// Replace the set of dealers that a damage event names with any object, and
/// return the set. The creation records each member. Damage that is one
/// occurrence for several dealers is another event. "That creature" of an
/// earlier choice is the set that the choice holds, which can be empty.
fn take_dealer_set(event: &mut ir::EventSpec, scope: &Scope) -> Option<ir::ObjectSet> {
    let ir::EventSpec::Damage(damage) = event else {
        return None;
    };
    // A watcher of one target records its dealer, so it also counts by
    // dealer alone.
    let targets = matches!(&damage.sources, ir::ObjectFilter::InSet(set)
        if matches!(**set, ir::ObjectSet::Targets(_)));
    let grouped = matches!(damage.grouping, ir::DamageGrouping::SourceRecipient)
        || targets && matches!(damage.grouping, ir::DamageGrouping::Source);
    if !grouped {
        return None;
    }
    let set = if let ir::ObjectFilter::InSet(set) = &damage.sources {
        (**set).clone()
    } else if let ir::ObjectFilter::SameObject(ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    }) = &damage.sources
        && scope.chosen_results.contains(&result.0)
    {
        ir::ObjectSet::Selected(ir::ResultId(result.0))
    } else {
        return None;
    };
    damage.sources = ir::ObjectFilter::Any;
    Some(set)
}

/// Replace the object that damage names as its dealer or as the damaged one
/// with any object, and return which it is and its part. The creation records
/// the object, as for a departure.
fn take_damage_object(event: &mut ir::EventSpec) -> Option<(Watched, DamageRecorded)> {
    let ir::EventSpec::Damage(damage) = event else {
        return None;
    };
    if let Some(object) = watched(&damage.sources) {
        damage.sources = ir::ObjectFilter::Any;
        return Some((object, DamageRecorded::Dealer));
    }
    let named = if let ir::DamageRecipients::Target { slot, index } = &damage.recipients {
        Watched::Target(slot.0, *index)
    } else if let ir::DamageRecipients::Objects(filter) = &damage.recipients {
        watched(filter)?
    } else {
        return None;
    };
    damage.recipients = ir::DamageRecipients::Objects(ir::ObjectFilter::Any);
    Some((named, DamageRecorded::Recipient))
}

/// Inside the created ability the watched object is the event's object.
struct AsEventSubject {
    slot: u16,
    index: u16,
}

impl VisitorMut for AsEventSubject {
    fn object_ref_end(&mut self, object: &mut ir::ObjectRef) {
        if matches!(object, ir::ObjectRef::Target { slot, index }
            if slot.0 == self.slot && *index == self.index)
        {
            *object = ir::ObjectRef::EventSubject;
        }
    }

    /// "It" can be all of an "up to one" group.
    fn object_set_end(&mut self, set: &mut ir::ObjectSet) {
        if self.index == 0 && matches!(set, ir::ObjectSet::Targets(slot) if slot.0 == self.slot) {
            *set = ir::ObjectSet::One(ir::ObjectRef::EventSubject);
        }
    }
}

/// Whether the body reads this slot of the creator.
struct UsesTarget {
    slot: u16,
    index: u16,
    found: bool,
}
impl Visitor for UsesTarget {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.found |= matches!(object, ir::ObjectRef::Target { slot, index }
            if slot.0 == self.slot && *index == self.index);
        !self.found
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        self.found |=
            self.index == 0 && matches!(set, ir::ObjectSet::Targets(slot) if slot.0 == self.slot);
        !self.found
    }
}

/// A nested trigger can introduce its own target slots; the enclosing
/// watcher cannot rebind them.
struct NestedTrigger(bool);
impl Visitor for NestedTrigger {
    fn operation(&mut self, operation: &ir::Operation) -> bool {
        if matches!(
            operation,
            ir::Operation::CreateTrigger { .. } | ir::Operation::CreateDelayedTrigger { .. }
        ) {
            self.0 = true;
            return false;
        }
        true
    }
}

/// The watched damage dealer is the matching event incarnation, not a new target.
struct AsDamageDealer {
    slot: u16,
    index: u16,
}

impl VisitorMut for AsDamageDealer {
    fn object_ref_end(&mut self, object: &mut ir::ObjectRef) {
        if matches!(object, ir::ObjectRef::Target { slot, index }
            if slot.0 == self.slot && *index == self.index)
        {
            *object = ir::ObjectRef::Damage(ir::DamageSubject::Source);
        }
    }

    /// "It" can be all of an "up to one" group.
    fn object_set_end(&mut self, set: &mut ir::ObjectSet) {
        if self.index == 0 && matches!(set, ir::ObjectSet::Targets(slot) if slot.0 == self.slot) {
            *set = ir::ObjectSet::One(ir::ObjectRef::Damage(ir::DamageSubject::Source));
        }
    }
}

/// Every event the watcher must observe happens after it exists (rule
/// 603.7a). A watcher of any object needs the creation to be the last thing
/// its resolution does, after no state change. A watcher of one object needs
/// only that the object has not left. A damage watcher needs only that the
/// resolution has dealt no damage and moved no permanent. A watcher of casts
/// needs only that the resolution has cast nothing.
fn check_timing(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    watcher: &NodeTriggered,
    one_object: bool,
    unchanged: bool,
) -> Lowered<()> {
    // Only a turn-based action declares attackers or blockers, or begins a
    // step, and only a player with priority activates an ability that uses the
    // stack (rule 602.1). So no instruction of this resolution is such an
    // event.
    if matches!(
        watcher.trigger.spec.event,
        TriggerEventKind::AttackersDeclared
            | TriggerEventKind::BecomesBlocking
            | TriggerEventKind::BecomesBlocked
            | TriggerEventKind::StepOrPhase
            | TriggerEventKind::AbilityActivated
    ) || watcher.trigger.spec.event == TriggerEventKind::SpellCast
        && scope.emitter.casts_no_spell()
    {
        return Ok(());
    }
    let gap = if !one_object && !scope.final_step {
        "created trigger before a later instruction"
    } else if !(unchanged
        || watcher.trigger.spec.event == TriggerEventKind::PermanentTapped
            && scope.emitter.only_destroys())
    {
        "created trigger after a state change"
    } else {
        return Ok(());
    };
    Err(refuse(lowering, operation, gap))
}

/// Whether the body so far emitted nothing that the watcher could miss, after
/// the limits of the creator that hold for each watcher.
fn check_creation(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    keeps: bool,
    damage: bool,
) -> Lowered<bool> {
    let unchanged = if damage {
        scope.emitter.deals_no_damage()
    } else {
        scope.emitter.only_continuous_creation()
            || keeps
                && scope
                    .emitter
                    .keeps_permanents(&performed::card_moves(scope))
    };
    // A mode hands its child to the whole modal ability.
    let slot =
        if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
            "modal created trigger"
        } else if scope.mana_productions != 0 && scope.resolution != Resolution::Activated {
            // Only the payment of an activated mana ability creates one.
            "created trigger in a mana ability"
        } else {
            return Ok(unchanged);
        };
    Err(refuse(lowering, operation, slot))
}

fn duration_kind(duration: &ir::Duration) -> Option<DurationKind> {
    use ir::Duration;
    match duration {
        Duration::EndOfTurn => Some(DurationKind::UntilEndOfTurn),
        Duration::UntilNextTurn(ir::PlayerRef::AbilityController) => {
            Some(DurationKind::UntilNextTurn {
                player: DurationPlayer::EffectController,
            })
        }
        // The cleanup step of that turn ends it (rule 514.2).
        Duration::UntilEndOfNextTurn(ir::PlayerRef::AbilityController) => {
            Some(DurationKind::UntilNextStep {
                player: DurationPlayer::EffectController,
                step: DurationStep::Cleanup,
            })
        }
        Duration::EndOfCombat => Some(DurationKind::UntilEndOfCombat),
        Duration::Indefinite => Some(DurationKind::Permanent),
        // The engine admits it only if the source is tapped as the ability
        // resolves (rule 611.2b).
        Duration::WhileMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        } => Some(DurationKind::WhileSourceRemainsTapped),
        Duration::UntilNextTurn(_)
        | Duration::UntilEndOfNextTurn(_)
        | Duration::WhileOnBattlefield(_)
        | Duration::WhileControlled { .. }
        | Duration::WhileMatches { .. }
        | Duration::WhileExiled(_)
        | Duration::UntilNext { .. }
        | Duration::DuringNextUntapStep(_)
        | Duration::DuringControllersNextUntapStep
        | Duration::DuringNextTurn(_)
        | Duration::Either(_)
        | Duration::UntilPaid { .. }
        | Duration::WhileAnyExiled(_)
        | Duration::UntilCast(_)
        | Duration::Primitive { .. }
        | Duration::ExtraTurn(_)
        | Duration::UntilEvent(_)
        | Duration::While(_)
        | Duration::WhileItMatches(_)
        | Duration::ThroughNextTurn
        | Duration::EndOfCombatOnNextTurn(_)
        | Duration::UntilNextUntapStep(_)
        | Duration::UntilLibraryTopChanges(_)
        | Duration::ExtraCombat(_)
        | Duration::WhilePlayerHasCounter { .. }
        | Duration::UntilAnotherExiled { .. }
        | Duration::DuringControllersNextUntapSteps(_)
        | Duration::UntilStateBasedActionsChecked
        | Duration::UntilEndOfNextUpkeep(_)
        | Duration::WhileFaceUpPlane(_)
        | Duration::WhileCastPermanentMatches { .. } => None,
    }
}

/// Admit only a watcher whose every part the created-trigger collector reads.
fn check_watcher(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    watcher: &NodeTriggered,
    release: Option<Release>,
) -> Lowered<()> {
    let NodeTriggered {
        condition,
        trigger,
        body,
        zones,
    } = watcher;
    let spec = &trigger.spec;
    let captures = trigger.captures.as_deref().unwrap_or(&[]);
    let zoneless = spec.from_zone.is_none() && spec.to_zone.is_none();
    let stack = event_stack_object::observes(spec);
    let keeps_stack_object = matches!(captures, [TriggerCapture::ActivatedStackAbility]);
    let (supported_condition, supported_captures, supported_subject) = if spec.event
        == TriggerEventKind::SpellCast
    {
        (
            zoneless
                && matches!(
                    spec.observation_condition,
                    None | Some(
                        TriggerObservationCondition::SpellCastOutsideHand
                            | TriggerObservationCondition::SpellCastFromHand
                            | TriggerObservationCondition::SpellManaValueParity { .. }
                            | TriggerObservationCondition::SpellManaValueAtMost(_)
                            | TriggerObservationCondition::SpellManaValueAtLeast(_)
                            | TriggerObservationCondition::SpellCardProperty(_)
                            | TriggerObservationCondition::SpellTargetsPermanentTypes(_)
                    )
                ),
            matches!(captures, [] | [TriggerCapture::SpellCaster]) || stack && keeps_stack_object,
            spec.subject == TriggerSubject::Any,
        )
    } else if spec.event == TriggerEventKind::AbilityActivated {
        (
            zoneless && spec.observation_condition.is_none(),
            captures.is_empty() || keeps_stack_object,
            // The description excludes mana abilities, which have no object.
            spec.subject == TriggerSubject::Any
                && (stack
                    || spec.object_filter.is_none()
                        && matches!(
                            spec.activation_kind_filter,
                            crate::TriggerActivationKindFilter::NonMana
                                | crate::TriggerActivationKindFilter::Loyalty
                        )),
        )
    } else if spec.event == TriggerEventKind::ZoneChange {
        (
            // "Your graveyard" is that of the player who controls the
            // created ability, which the collector tests.
            !zoneless
                && matches!(
                    spec.observation_condition,
                    None | Some(TriggerObservationCondition::ToSourceControllersZone)
                ),
            matches!(
                captures,
                [] | [TriggerCapture::ZoneChangeSuccessor | TriggerCapture::ZoneChangePredecessor]
            ),
            spec.subject == TriggerSubject::Any,
        )
    } else if spec.event == TriggerEventKind::Damage {
        (
            zoneless
                && matches!(
                    spec.observation_condition,
                    None | Some(TriggerObservationCondition::DamagedPermanent(_))
                ),
            captures.is_empty(),
            matches!(
                spec.subject,
                TriggerSubject::MatchingDamage(_) | TriggerSubject::ControlledCreatureCombatDamage
            ),
        )
    } else if matches!(
        spec.event,
        TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped
    ) {
        (
            zoneless && spec.observation_condition.is_none(),
            captures.is_empty(),
            described(spec)
                || release.is_some() && spec.subject == TriggerSubject::Source
                || spec.subject == TriggerSubject::Any
                    && spec.object_filter.is_none()
                    && spec.controller_scope == TriggerControllerScope::Any,
        )
    } else if spec.event == TriggerEventKind::AttackersDeclared {
        let shaped = described(spec) || grouped(spec);
        let declaration = declared(spec);
        (
            zoneless && (shaped || spec.observation_condition.is_none()),
            matches!(captures, [] | [TriggerCapture::DefendingPlayer] if shaped)
                // The members of the declaration, "those creatures".
                || matches!(captures, [TriggerCapture::EventMembers] if shaped || declaration)
                || captures.is_empty() && declaration,
            shaped || declaration,
        )
    } else if matches!(
        spec.event,
        TriggerEventKind::BecomesBlocking | TriggerEventKind::BecomesBlocked
    ) {
        (
            zoneless && spec.observation_condition.is_none(),
            captures.is_empty(),
            described(spec) || grouped(spec),
        )
    } else if matches!(
        spec.event,
        TriggerEventKind::LifeGain | TriggerEventKind::LifeChange
    ) {
        (
            zoneless && spec.observation_condition.is_none() && spec.object_filter.is_none(),
            matches!(
                captures,
                [] | [TriggerCapture::LifeGained | TriggerCapture::LifeLost]
            ),
            spec.subject == TriggerSubject::Any,
        )
    } else if spec.event == TriggerEventKind::StepOrPhase {
        (
            zoneless
                && spec.observation_condition.is_none()
                && spec.object_filter.is_none()
                && spec.controller_scope != TriggerControllerScope::ChosenPlayer,
            captures.is_empty(),
            spec.subject == TriggerSubject::Any,
        )
    } else {
        return Err(refuse(lowering, operation, "created trigger event"));
    };
    // "To a player or planeswalker" is two damage events of one ability.
    let other_events = trigger
        .alternatives
        .iter()
        .any(|other| other.event != TriggerEventKind::Damage || spec.event != other.event);
    let slot = if other_events || !spec.additional_events.is_empty() && !stack && release.is_none()
    {
        "created trigger with several events"
    } else if !supported_subject {
        "created trigger watched object"
    } else if !supported_condition
        || spec.step.is_some() != (spec.event == TriggerEventKind::StepOrPhase)
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        // The observer of moves tests the clause with the controller and the
        // source that the creation recorded (rules 603.4 and 603.7e).
        || (condition.is_some() || spec.intervening_condition.is_some())
            && spec.event != TriggerEventKind::ZoneChange
    {
        "created trigger event condition"
    } else if !supported_captures {
        "created trigger event value"
    } else if zones.is_some()
        || body.scheduled.as_ref().is_some_and(|part| !part.can_nest())
        || !body.emblem.is_empty()
        || body.modes.is_some()
        || !body.continuous_grants.is_empty() && !cast_spell_grant(watcher)
        || body.keyword_actions.contains("Cloak")
    {
        "created trigger body ability"
    } else {
        return Ok(());
    };
    Err(refuse(lowering, operation, slot))
}

/// A cast watcher may grant one already-lowered ability to the spell of its
/// event. The created watcher is compiled as a linked child of the printed
/// ability; its grant companion takes that printed ability's reserved grant
/// ordinal. `check_grant_links` also rejects another granting body on the
/// same printed ability, so the companion cannot alias an unrelated grant.
fn cast_spell_grant(watcher: &NodeTriggered) -> bool {
    let body = &watcher.body;
    let Some(spell) = body
        .event_spell
        .filter(|spell| body.program.parameters.contains(spell))
    else {
        return false;
    };
    let mut grants = body
        .continuous
        .iter()
        .filter(|program| crate::compiler_ability_grant::placeholder_index(program) == Some(0));
    let Some(grant) = grants.next() else {
        return false;
    };
    let Some(affected) = grant.captures.first() else {
        return false;
    };
    // The grant's recipient must be the event spell itself, not a different
    // object beside an unrelated read of that spell.
    let captures = body.program.operations.iter().filter(|operation| {
        matches!(operation, Operation::Capture { capture_tag, .. } if *capture_tag == affected.tag)
    }).count();
    let captures_spell = body.program.operations.windows(2).any(|pair| {
        matches!(pair,
            [Operation::AsTarget { out, input }, Operation::Capture { capture_tag, value }]
                if *input == spell && *value == *out && *capture_tag == affected.tag
        )
    });
    watcher.trigger.spec.event == TriggerEventKind::SpellCast
        && watcher
            .trigger
            .captures
            .as_deref()
            .unwrap_or(&[])
            .is_empty()
        && matches!(body.continuous_grants.as_slice(), [part]
            if part.role == group::PartRole::ContinuousGrantCompanion)
        && grants.next().is_none()
        && body
            .continuous
            .iter()
            .filter_map(crate::compiler_ability_grant::placeholder_index)
            .eq([0])
        && captures == 1
        && captures_spell
}

/// "Whenever you attack", and "whenever a creature attacks you or a
/// planeswalker you control". The collector of a declaration tests both.
fn declared(spec: &crate::TriggerSpec) -> bool {
    use TriggerControllerScope as Scope;
    spec.object_filter.is_none()
        && !spec.exclude_source
        && (matches!(
            (spec.subject, spec.controller_scope),
            (TriggerSubject::Any, Scope::Any | Scope::SourceController)
        ) || spec.subject == TriggerSubject::AttackerAgainstController
            && spec.controller_scope == Scope::Any)
}

/// The shapes of a subject that the collector of a declaration or a tap tests
/// for a created watcher.
fn described(spec: &crate::TriggerSpec) -> bool {
    group_trigger::is_described(spec)
        && spec.controller_scope == TriggerControllerScope::Any
        && !spec.exclude_source
}

fn grouped(spec: &crate::TriggerSpec) -> bool {
    spec.subject == TriggerSubject::SimultaneousMatching
        && matches!(
            spec.object_filter,
            Some(crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                ..
            })
        )
}
