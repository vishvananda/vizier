//! A condition on one object that `object_condition` has no read for: the
//! permanent that the source is attached to, the object that paid an
//! activation cost (rules 608.2c and 608.2h) and the top card of a library.
//! It also owns the parity of a number of counters, which no predicate states.
//!
//! Work: one membership test over at most one object, or one sum over the
//! counters of one object.
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CounterKind, IntegerComparison, IntegerDivisionRounding, ObjectPredicate,
    Operation, QueryKind, RegionKind, Register, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{
    attachment, filter, flow, movement, object_condition, objects, payment_input, players, trigger,
    vocabulary,
};

/// "An even number of counters on it" (rule 122.1).
#[derive(Clone, Copy)]
pub(super) struct CounterParity {
    /// `None` counts the counters of every kind together.
    kind: Option<CounterKind>,
    /// The remainder of the printed number divided by two.
    remainder: i64,
    same: bool,
}

impl CounterParity {
    /// The Boolean of the test on `object`, a live or departed object. The
    /// query reads the number of counters that it has or last had.
    pub(super) fn push(self, scope: &mut Scope, object: Register) -> Register {
        let tag = scope
            .emitter
            .constant(self.kind.map_or(0, CounterKind::runtime_tag));
        let count = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: count,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: vec![object, tag],
        });
        let two = scope.emitter.constant(2);
        let half = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedDivide {
            out: half,
            dividend: count,
            divisor: two,
            rounding: IntegerDivisionRounding::Floor,
        });
        let even = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedMultiply {
            out: even,
            left: half,
            right: two,
        });
        let remainder = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: remainder,
            left: count,
            right: even,
        });
        let wanted = scope.emitter.constant(self.remainder);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: remainder,
            right: wanted,
            comparison: if self.same {
                IntegerComparison::Equal
            } else {
                IntegerComparison::NotEqual
            },
        });
        out
    }
}

pub(super) fn after_placement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Option<Register>> {
    // A source-relative placement is guarded by its battlefield presence.
    // The cursor commits that proposal, including replacement effects, before
    // this read of the same source incarnation and its last-known counters.
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
        && scope.final_step
        && scope.source_counter_placement.is_some()
        && let Some(source) = scope.source_object()
        && let Some(parity) = lowering.field("filter", |lowering| {
            counter_parity(lowering, filter).transpose()
        })?
    {
        scope.source_counter_placement = None;
        scope.counts_after_change = true;
        return Ok(Some(parity.push(scope, source)));
    }
    // The counter proposal and this live read are adjacent in the deployed
    // staged cursor, so replacements have committed before the count is read.
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter:
            ir::ObjectFilter::Counters {
                comparison: ir::Comparison::GreaterOrEqual,
                kind: Some(kind),
                value: ir::Expr::Constant(threshold @ 1..),
            },
    } = condition
        && scope.final_step
        && let Some((placed, source, counter)) = scope.source_counter_placement.take()
        && super::vocabulary::counter_kind(lowering, kind)? == placed
    {
        let count = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: count,
            kind: QueryKind::ObjectCounterCount,
            inputs: vec![source, counter],
        });
        let threshold = scope.emitter.constant(*threshold);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: count,
            right: threshold,
            comparison: IntegerComparison::GreaterThanOrEqual,
        });
        scope.source_counter_test = Some(count);
        scope.counts_after_change = true;
        return Ok(Some(out));
    }
    Ok(None)
}

/// The parity test that `filter` states. `None` is another filter.
pub(super) fn counter_parity(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<CounterParity>> {
    let ir::ObjectFilter::Counters {
        comparison,
        kind,
        value: ir::Expr::Constant(value),
    } = filter
    else {
        return None;
    };
    let same = match comparison {
        ir::Comparison::SameParity => true,
        ir::Comparison::DifferentParity => false,
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::Greater
        | ir::Comparison::GreaterOrEqual
        | ir::Comparison::Less
        | ir::Comparison::LessOrEqual => return None,
    };
    let kind = kind
        .as_ref()
        .map(|kind| vocabulary::counter_kind(lowering, kind))
        .transpose();
    Some(kind.map(|kind| CounterParity {
        kind,
        remainder: value.rem_euclid(2),
        same,
    }))
}

/// The player whose library's top card `object` names.
pub(super) fn top_of_library(object: &ir::ObjectRef) -> Option<&ir::PlayerRef> {
    top_of_zone(object)
        .filter(|(_, zone)| *zone == RegionKind::Library)
        .map(|(player, _)| player)
}

/// The player and ordered zone whose top card `object` names.
pub(super) fn top_of_zone(object: &ir::ObjectRef) -> Option<(&ir::PlayerRef, RegionKind)> {
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(player),
                zone,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    let region = match zone {
        ir::EventZone::Library => RegionKind::Library,
        ir::EventZone::Graveyard => RegionKind::Graveyard,
        ir::EventZone::Battlefield
        | ir::EventZone::Exile
        | ir::EventZone::Hand
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => return None,
    };
    Some((player, region))
}

/// "If the top card of your library is a nonland card" or "If the top card of
/// target player's graveyard is a creature card" in a resolving body that has
/// changed nothing, so the read is of the card at its instruction. `None` is
/// another condition or a later read.
pub(super) fn zone_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let (player, zone) = top_of_zone(object)?;
    scope
        .emitter
        .reading_initial_state()
        .then(|| top_card(lowering, scope, condition, player, zone, filter))
}

/// A test on the top card of a library or graveyard. The program selects that
/// one card and keeps only the answer, so no player learns a hidden card from
/// the read. An empty zone has no card, and the test is false. The test reads
/// only what the card is, which it has in every zone.
pub(super) fn top_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    player: &ir::PlayerRef,
    zone: RegionKind,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let owner = lowering.field("object", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let selection = lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            names: true,
            card_subtypes: true,
            ..filter::Reads::default()
        };
        filter::lower_reading(lowering, scope, reads, filter)
    })?;
    let Some(predicate) = selection
        .predicate
        .filter(|predicate| selection.zone.is_none() && object_condition::lasting(predicate))
    else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("facts of a library card"),
        ));
    };
    let inputs = filter::registers(lowering, scope, selection.inputs)?;
    let region = movement::resolve_region(scope, zone, Some(owner));
    let one = scope.emitter.constant(1);
    let top = objects::top_cards(scope, region, one, 1);
    let matched = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: matched,
        objects: top,
        predicate,
        inputs,
        maximum: 1,
    });
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![matched],
    });
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: one,
    });
    Ok(out)
}

/// A test on the object that paid a cost. `None` is a condition on another
/// object.
pub(super) fn paid_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let paid = payment_input::object(scope, object)?;
    Some(read_paid(lowering, scope, |lowering, scope| {
        let (predicate, inputs) = retained(lowering, scope, condition, filter)?;
        flow::object_matches(lowering, scope, paid, predicate, inputs)
    }))
}

/// Emit a read of an object that paid a cost. It reads that object's last
/// known information, which nothing changes, so the read has the same answer
/// at every point of the resolution. It is made before the first effect.
pub(super) fn read_paid<T>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    read: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<T>,
) -> Lowered<T> {
    let now = scope.emitter.reading_initial_state();
    scope.emitter.open_block();
    let lowered = read(lowering, scope);
    let operations = scope.emitter.close_block();
    let out = lowered?;
    for operation in operations {
        if now {
            scope.emitter.push(operation);
        } else {
            scope.emitter.push_prelude(operation);
        }
    }
    Ok(out)
}

/// The predicate of a test on an object that can have left its zone.
fn retained(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    filter: &ir::ObjectFilter,
) -> Lowered<(ObjectPredicate, Vec<filter::Input>)> {
    let selection = lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            computed: true,
            ..filter::Reads::default()
        };
        filter::lower_reading(lowering, scope, reads, filter)
    })?;
    let Some(predicate) = selection.predicate.filter(|_| selection.zone.is_none()) else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("retained object condition"),
        ));
    };
    if !trigger::last_known(&predicate) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(trigger::retention_gap(&predicate)),
        ));
    }
    Ok((predicate, selection.inputs))
}

/// "If equipped creature is ..., ...". A source with no host makes the engine
/// perform neither branch. That is the printed result only when the branch of
/// a false test does nothing but act on the host. `None` is a condition on
/// another object.
pub(super) fn host_branch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    inverted: bool,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<()>> {
    let ir::Condition::ObjectMatches {
        object: object @ ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment),
        filter,
    } = condition
    else {
        return None;
    };
    Some(attached(
        lowering,
        scope,
        (condition, inverted),
        (object, attachment.as_ref(), filter),
        (then, otherwise),
    ))
}

fn attached(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (condition, inverted): (&ir::Condition, bool),
    (object, attachment, filter): (&ir::ObjectRef, &ir::ObjectRef, &ir::ObjectFilter),
    (then, otherwise): (&ir::Program, &ir::Program),
) -> Lowered<()> {
    let false_branch = if inverted { then } else { otherwise };
    if !false_branch.instructions.iter().all(acts_on_host) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("branch for a source that is attached to nothing"),
        ));
    }
    // The host is read where the instruction stands, and no earlier effect
    // may have changed what the test reads (rule 608.2h).
    if !(scope.emitter.reading_initial_state() || super::object_condition::taps_only(scope, filter))
        || !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("moment of an object condition"),
        ));
    }
    let test = lowering.field("condition", |lowering| {
        let (predicate, inputs) = retained(lowering, scope, condition, filter)?;
        let host = attachment::attached_host_object(lowering, scope, object, attachment)?;
        flow::object_matches(lowering, scope, host, predicate, inputs)
    });
    let (then, otherwise) = super::event_successor::exclusive(
        lowering,
        scope,
        |lowering, scope| flow::branch(lowering, scope, "then", then),
        |lowering, scope| flow::branch(lowering, scope, "otherwise", otherwise),
    );
    let operation = flow::conditional(test?, inverted, then?, otherwise?);
    scope.emitter.push(operation);
    Ok(())
}

/// Counters put on the permanent that the source is attached to.
fn acts_on_host(instruction: &ir::Instruction) -> bool {
    let ir::Instruction::Effect {
        operation: ir::Operation::PutCounters { placements },
        ..
    } = instruction
    else {
        return false;
    };
    placements.iter().all(|placement| {
        matches!(
            &placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(
                ir::ObjectRef::AttachedTo(source) | ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
            )) if matches!(source.as_ref(), ir::ObjectRef::Source)
        )
    })
}

/// "If this creature is on the battlefield", read as the ability resolves.
pub(super) fn source_zone(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches {
        object: object @ ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return None;
    };
    let count = in_zone(object, filter)?;
    // The source of an ability of another zone is not the card that the
    // named zone holds now.
    if zone_outside_abilities(lowering.zones.as_deref(), filter) {
        return None;
    }
    Some(super::flow::lower_condition(lowering, scope, &count))
}

/// A trigger condition reads the card where the ability functions. An
/// ability that does not function there cannot trigger (rule 113.6).
pub(super) fn zone_outside_abilities(
    zones: Option<&[crate::AbilityZone]>,
    filter: &ir::ObjectFilter,
) -> bool {
    let parts = if let ir::ObjectFilter::AnyOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let functions = |zone| zones.is_some_and(|zones| zones.contains(&zone));
    // One of the named zones must be a zone of the ability. An ability with
    // no declared zone functions on the battlefield.
    !parts.iter().any(|part| {
        let ir::ObjectFilter::InZone(
            ir::ZoneScope::Shared(zone) | ir::ZoneScope::Players { zone, .. },
        ) = part
        else {
            return false;
        };
        match zone {
            ir::EventZone::Battlefield => {
                zones.is_none() || functions(crate::AbilityZone::Battlefield)
            }
            ir::EventZone::Graveyard => functions(crate::AbilityZone::Graveyard),
            ir::EventZone::Exile => functions(crate::AbilityZone::Exile),
            ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck => false,
        }
    })
}

/// "If this card is in your graveyard", "if it's on the battlefield": a test
/// of the zone of one object is the count of that object among the objects of
/// that public zone. An object that left a zone is a new object (rule 400.7), so the
/// count is zero for it. One pass over the named zone.
pub(super) fn in_zone(object: &ir::ObjectRef, filter: &ir::ObjectFilter) -> Option<ir::Condition> {
    if let ir::ObjectFilter::AnyOf(parts) = filter {
        let zones = parts
            .iter()
            .map(|part| in_zone(object, part))
            .gather::<Option<Vec<_>>>()?;
        return (!zones.is_empty()).then_some(ir::Condition::AnyOf(zones));
    }
    let ir::ObjectFilter::InZone(scope) = filter else {
        return None;
    };
    // Another reference can name the object before it moved, which no zone
    // holds after the move (rule 400.7).
    if !matches!(object, ir::ObjectRef::Source) {
        return None;
    }
    let (ir::ZoneScope::Shared(zone) | ir::ZoneScope::Players { zone, .. }) = scope;
    let kind = match zone {
        ir::EventZone::Battlefield => ir::ObjectKind::Permanent,
        ir::EventZone::Graveyard | ir::EventZone::Exile => ir::ObjectKind::Card,
        // A hidden zone is not counted by its cards, and no reader selects
        // the objects of the other zones.
        ir::EventZone::Hand
        | ir::EventZone::Library
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => return None,
    };
    Some(ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: scope.clone(),
            kind,
            filter: ir::ObjectFilter::SameObject(object.clone()),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    })
}
