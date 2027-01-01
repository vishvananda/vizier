//! Moving counters (rule 122.5): remove them from one permanent and put them
//! on another. The move action takes a complete number or nothing, so a
//! larger number is first cut to what is there (rule 609.3). A move of a
//! named kind costs one query and one action, whatever the number is.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{DecisionKind, QueryKind, SelectorKind};

use crate::oracle_node::listed_choice::ask_from;

use super::{
    ActionKind, Capability, Extent, Lowered, Lowering, NodeCapability, Operation, Register, Scope,
    ValueType, apply, ir, objects, vocabulary,
};
use crate::oracle_node::context::Refused;

/// How many counters of the named kind move.
enum Number<'a> {
    One,
    Stated(&'a ir::Expr),
    /// The controller chooses as the counters move (rule 608.2d).
    Chosen,
    All,
}

pub(super) fn move_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::MoveCounters {
        actor,
        from,
        to,
        kind,
        amount,
    } = operation
    else {
        unreachable!()
    };
    if !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) {
        return Err(gap(lowering, operation, "counters moved by another player"));
    }
    if kind.is_none() && matches!(amount, ir::MovedCounters::AnyNumber) {
        return any_number(lowering, scope, operation, from, to);
    }
    if kind.is_some()
        && matches!(amount, ir::MovedCounters::AnyNumber)
        && !matches!(from, ir::ObjectSet::One(_))
    {
        return named_from_others(lowering, scope, operation, from, to, kind.as_ref());
    }
    if kind.is_none() && !matches!(amount, ir::MovedCounters::All) {
        return chosen_kind(lowering, scope, operation, from, to, amount);
    }
    let number = match amount {
        ir::MovedCounters::One | ir::MovedCounters::Exactly(ir::Expr::Constant(1)) => Number::One,
        ir::MovedCounters::Exactly(number) => Number::Stated(number),
        ir::MovedCounters::All => Number::All,
        ir::MovedCounters::AnyNumber if kind.is_some() => Number::Chosen,
        ir::MovedCounters::AnyNumber | ir::MovedCounters::AtLeast(_) => {
            return Err(gap(
                lowering,
                operation,
                "choosing how many counters to move",
            ));
        }
        ir::MovedCounters::OneOfEachKindMissing => {
            return Err(gap(
                lowering,
                operation,
                "moving one counter of each missing kind",
            ));
        }
    };
    let ir::ObjectSet::One(from) = from else {
        return Err(gap(
            lowering,
            operation,
            "moving counters from several objects at once",
        ));
    };
    // No kind is every kind on the donor (rule 122.5).
    let counter = match kind {
        Some(kind) => {
            Some(lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?)
        }
        None => None,
    };
    // The recipient set is chosen at resolution and is never targeted. One
    // counter supply bounds all the recipient questions together (122.5).
    if let (
        Number::Chosen,
        Some(counter),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        },
    ) = (&number, counter, to)
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
    {
        let objects::Objects::Set(recipients, _) =
            lowering.field("to", |lowering| objects::lower_objects(lowering, scope, to))?
        else {
            return Err(gap(
                lowering,
                operation,
                "one object as a divided counter set",
            ));
        };
        let donor = lowering.field("from", |lowering| {
            objects::lower_object(lowering, scope, from)
        })?;
        let donor = super::super::object_refs::object_of(scope, donor);
        let controller = scope.controller();
        let tag = scope.emitter.constant(counter.runtime_tag());
        scope
            .keywords
            .extend(crate::GrantedKeyword::from_counter(counter));
        apply(
            scope,
            ActionKind::DistributeMovedCounters,
            vec![controller, recipients, donor, tag],
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    let recipients =
        lowering.field("to", |lowering| objects::lower_objects(lowering, scope, to))?;
    if matches!(recipients, objects::Objects::Set(_, 2..)) {
        return Err(gap(
            lowering,
            operation,
            "counters divided among several recipients",
        ));
    }
    let donor = lowering.field("from", |lowering| {
        objects::lower_object(lowering, scope, from)
    })?;
    let source = objects::as_target(scope, donor);
    scope
        .keywords
        .extend(counter.and_then(crate::GrantedKeyword::from_counter));
    let emit = |lowering: &mut Lowering, scope: &mut Scope, recipient: Register| {
        // The action names the recipient as one object.
        let recipient = super::super::object_refs::object_of(scope, recipient);
        let every = vizier_rules::EVERY_COUNTER_KIND;
        let tag = scope
            .emitter
            .constant(counter.map_or(every, vizier_rules::CounterKind::runtime_tag));
        let count = match number {
            Number::One => scope.emitter.constant(1),
            // The action counts each kind of an every-kind move itself.
            Number::All if counter.is_none() => scope.emitter.constant(0),
            Number::All => present(scope, donor, tag),
            Number::Chosen => {
                let present = present(scope, donor, tag);
                chosen(scope, present)
            }
            Number::Stated(stated) => {
                let stated = lowering.field("amount", |lowering| {
                    super::super::values::nonnegative(lowering, scope, stated)
                })?;
                let present = present(scope, donor, tag);
                smaller(scope, stated, present)
            }
        };
        apply(
            scope,
            ActionKind::TransferCounters,
            vec![source, recipient, tag, count],
            1,
        );
        Ok(())
    };
    match recipients {
        objects::Objects::One(recipient) => emit(lowering, scope, recipient),
        // "Up to one target": no target, no move.
        objects::Objects::Set(set, _) => objects::each_optional(lowering, scope, set, emit),
    }
}

/// A named kind from other controlled permanents to the source. The engine
/// asks for a separate number on each holder while enforcing the named kind.
fn named_from_others(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::ObjectSet,
    to: &ir::ObjectSet,
    kind: Option<&oracle_ir::counter::CounterKind>,
) -> Lowered<()> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = from
    else {
        return Err(gap(
            lowering,
            operation,
            "moving counters from several objects at once",
        ));
    };
    let own_permanents = parts.iter().any(|part| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    });
    let other = parts.iter().any(|part| {
        matches!(part,
        ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(),
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
    });
    if parts.len() != 2
        || !own_permanents
        || !other
        || !matches!(to, ir::ObjectSet::One(ir::ObjectRef::Source))
        || !matches!(
            kind,
            Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1))
        )
    {
        return Err(gap(
            lowering,
            operation,
            "moving counters from several objects at once",
        ));
    }
    let counter = lowering.field("kind", |lowering| {
        vocabulary::counter_kind(lowering, kind.expect("checked counter kind"))
    })?;
    let objects::Objects::Set(holders, _) = lowering.field("from", |lowering| {
        objects::lower_objects(lowering, scope, from)
    })?
    else {
        return Err(gap(
            lowering,
            operation,
            "moving counters from several objects at once",
        ));
    };
    let destination = lowering.field("to", |lowering| {
        objects::lower_object(lowering, scope, &ir::ObjectRef::Source)
    })?;
    let destination = objects::as_target(scope, destination);
    let controller = scope.controller();
    let least = scope.emitter.constant(0);
    let most = scope.emitter.constant(i64::from(u32::MAX));
    let tag = scope.emitter.constant(counter.runtime_tag());
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    apply(
        scope,
        ActionKind::MoveChosenCountersOfKind,
        vec![controller, holders, destination, least, most, tag],
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// "Move any number of counters from among creatures you control onto that
/// creature": a number for each kind of each donor (rule 122.5).
fn any_number(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::ObjectSet,
    to: &ir::ObjectSet,
) -> Lowered<()> {
    let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = to else {
        return Err(gap(
            lowering,
            operation,
            "moving counters onto a permanent that is no target",
        ));
    };
    let donors = ir::Recipients::Objects(from.clone());
    let holders = super::counter_totals::holders(lowering, scope, operation, &donors)?;
    let destination =
        super::remove_counters::permanent_target(lowering, scope, operation, slot.0, *index)?;
    let count = ir::Count::AnyNumber;
    let Some(bounds) = super::counter_totals::bounds(lowering, scope, &count) else {
        return Err(gap(
            lowering,
            operation,
            "choosing how many counters to move",
        ));
    };
    super::counter_totals::move_to(scope, holders, destination, bounds?);
    Ok(())
}

/// A number from zero to `present`, which the controller chooses. One choice
/// offers no more numbers than any number choice does.
pub(in crate::oracle_node) fn chosen(scope: &mut Scope, present: Register) -> Register {
    let most = scope
        .emitter
        .constant(i64::from(vizier_rules::NUMBER_RANGE_MAX));
    let most = smaller(scope, present, most);
    let none = scope.emitter.constant(0);
    let number = ask_from(
        scope,
        SelectorKind::NumberRangeOptions,
        vec![none, most],
        DecisionKind::Branch,
        ValueType::Int,
        u16::from(vizier_rules::NUMBER_RANGE_MAX) + 1,
    );
    // The move that follows reads it.
    scope.unread_choice = None;
    number
}

fn gap(lowering: &mut Lowering, operation: &ir::Operation, missing: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}

/// The counters of one kind that `donor` has at this instruction, or last
/// had. The action moves nothing from an object that left.
fn present(scope: &mut Scope, donor: Register, tag: Register) -> Register {
    let donor = super::super::object_refs::object_of(scope, donor);
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectReferenceCounterCount,
        inputs: vec![donor, tag],
    });
    count
}

/// `left - max(0, left - right)`.
pub(in crate::oracle_node) fn smaller(
    scope: &mut Scope,
    left: Register,
    right: Register,
) -> Register {
    let excess = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: excess,
        left,
        right,
    });
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out,
        left,
        right: excess,
    });
    out
}

/// Both the optional instruction and the later choice read these same
/// incarnations. No permanent is selected again on resolution (CR 608.2b).
fn triggered_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::ObjectSet,
    to: &ir::ObjectSet,
) -> Lowered<()> {
    use super::super::{event_subject, object_refs};
    let target = |set: &ir::ObjectSet, slot: u16| {
        let ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: found,
            index: 0,
        }) = set
        else {
            return None;
        };
        scope
            .bindings
            .sole_target(slot)
            .filter(|binding| found.0 == slot && binding.permanent)
            .map(|binding| binding.register)
    };
    let endpoints = if let (Some(donor), Some(recipient)) = (target(from, 0), target(to, 1)) {
        Some((donor, recipient))
    } else if matches!(from, ir::ObjectSet::One(ir::ObjectRef::Source))
        && let ir::ObjectSet::One(subject @ ir::ObjectRef::EventSubject) = to
        && let Some(recipient) = object_refs::event_object(scope, subject)
        && event_subject::names_permanent(scope, subject)
    {
        scope.source().map(|donor| (donor, recipient))
    } else {
        None
    };
    let Some((donor, recipient)) = endpoints else {
        return Err(gap(
            lowering,
            operation,
            "counter move without two permanent references",
        ));
    };
    scope.optional_counter_transfer = Some((donor, recipient));
    let recipient = objects::as_target(scope, recipient);
    let player = scope.controller();
    let count = scope.emitter.constant(1);
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(ValueType::CounterKind);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::CounterKindsForTransfer,
        inputs: vec![donor, recipient],
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::Choose {
        out: chosen,
        player,
        options,
        kind: DecisionKind::CounterKind,
        continuation_slot,
        maximum: 1,
    });
    apply(
        scope,
        ActionKind::TransferChosenCounters,
        vec![donor, recipient, chosen, count],
        1,
    );
    Ok(())
}

/// CR 122.5, 608.2d. The validated donor must have counters and the
/// recipient must be present. A last-known recipient cannot receive a counter.
pub(in crate::oracle_node) fn transfer_conditions(
    scope: &mut Scope,
    (donor, recipient): (Register, Register),
) -> [Register; 2] {
    let zero = scope.emitter.constant(0);
    let total = present(scope, donor, zero);
    let has_counters = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: has_counters,
        comparison: vizier_rules::IntegerComparison::GreaterThan,
        left: total,
        right: zero,
    });
    let recipient = super::super::object_refs::object_of(scope, recipient);
    let battlefield =
        super::movement::resolve_region(scope, vizier_rules::RegionKind::Battlefield, None);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::Query {
        out: present,
        kind: QueryKind::ObjectInRegion,
        inputs: vec![recipient, battlefield],
    });
    [has_counters, present]
}

/// A kind that the controller chooses from the donor at resolution.
fn chosen_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    from: &ir::ObjectSet,
    to: &ir::ObjectSet,
    amount: &ir::MovedCounters,
) -> Lowered<()> {
    let missing = match amount {
        ir::MovedCounters::One => None,
        ir::MovedCounters::All
        | ir::MovedCounters::Exactly(_)
        | ir::MovedCounters::AnyNumber
        | ir::MovedCounters::AtLeast(_)
        | ir::MovedCounters::OneOfEachKindMissing => Some("choosing which counters to move"),
    };
    if let Some(missing) = missing {
        return Err(gap(lowering, operation, missing));
    }
    if scope.resolution == super::super::bindings::Resolution::Triggered
        && scope.optional_payment_context
        && scope.branch_blocks == 1
        && scope.extent == Extent::Whole
        && scope.emitter.nothing_precedes()
    {
        return triggered_choice(lowering, scope, operation, from, to);
    }
    if scope.resolution != super::super::bindings::Resolution::Activated
        || scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
    {
        return Err(gap(
            lowering,
            operation,
            "a counter kind choice outside a linear activated ability",
        ));
    }
    let permanent_target = |set: &ir::ObjectSet, slot: u16| {
        matches!(set, ir::ObjectSet::One(ir::ObjectRef::Target { slot: ir::TargetSlot(found), index: 0 })
            if *found == slot)
            && scope
                .bindings
                .sole_target(slot)
                .is_some_and(|binding| binding.permanent)
    };
    let two_targets = permanent_target(from, 0) && permanent_target(to, 1);
    if two_targets {
        scope.controller();
        if scope.emitter.append_chosen_counter_move() {
            return Ok(());
        }
    }
    Err(gap(
        lowering,
        operation,
        "a counter kind choice between other than two permanent targets",
    ))
}
