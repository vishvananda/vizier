use super::{
    ActionKind, Capability, Extent, Lowered, Lowering, NodeCapability, Operation, ProposalKind,
    Register, Scope, ValueType, apply, ir, objects, propose, vocabulary,
};
use vizier_rules::{
    DecisionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, QueryKind, SelectorKind,
};

/// Operand of the untap-step replacement procedure. The operation owner
/// checks the removal independently of the event and its counter guard.
pub(in crate::oracle_node) fn replacement_event_removal(
    operation: &ir::Operation,
) -> Option<crate::CounterKind> {
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
            kind: Some(kind),
            amount: ir::CounterAmount::All,
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    vocabulary::resolved_counter(kind)
}

/// The history selection and the removal carry the same counter identity.
/// The consumer decides which subscription can execute this fact.
pub(in crate::oracle_node) fn marked_land_removal(
    operation: &ir::Operation,
) -> Option<crate::CounterKind> {
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(objects),
            kind: Some(kind),
            amount: ir::CounterAmount::All,
            selection:
                Some(ir::SelectionChoice {
                    count: ir::Count::Exactly(ir::Expr::Constant(1)),
                    player: ir::PlayerRef::AbilityController,
                }),
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let counter = vocabulary::resolved_counter(kind)?;
    super::super::object_history::marked_land_history(objects, counter).then_some(counter)
}

pub(super) fn remove_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    removals: &[ir::CounterRemoval],
) -> Lowered<()> {
    if scope.resolution == super::super::bindings::Resolution::Triggered
        && scope.extent == Extent::Step
        && !scope.final_step
        && scope.emitter.program_is_empty()
        && scope.bindings.has_source()
        && !scope.bindings.announces()
        && scope.source_counter_removal.is_none()
        && scope.counter_sacrifice_follows
        && let [
            ir::CounterRemoval {
                player: ir::PlayerRef::AbilityController,
                recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                kind: Some(kind),
                amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))),
                selection: None,
            },
        ] = removals
    {
        let kind = vocabulary::counter_kind(lowering, kind)?;
        scope.source_counter_removal =
            Some(super::super::bindings::SourceCounterRemoval::Removed(kind));
        return Ok(());
    }
    if let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(object)),
            kind: Some(kind),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(n @ 1..))),
            selection: None,
        },
    ] = removals
        && (matches!(object, ir::ObjectRef::Source)
            || scope.scheduled_source_subject && matches!(object, ir::ObjectRef::EventSubject)
            // A payment has tested that the target holds the counters.
            || scope.paying_cost && matches!(object, ir::ObjectRef::Target { .. }))
        && u32::try_from(*n).is_ok()
    {
        let counter = vocabulary::counter_kind(lowering, kind)?;
        let recipient = if scope.attached_tap_source {
            let source = scope.source_object().ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })?;
            scope.emitter.capture_attached_event_source(source);
            scope.attached_tap_source_bound = true;
            scope.uses_attached_object = true;
            objects::as_target(scope, source)
        } else {
            objects::lower_object(lowering, scope, object)?
        };
        let tag = scope.emitter.constant(counter.runtime_tag());
        let delta = scope.emitter.constant(-*n);
        propose(
            scope,
            ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[recipient, tag, delta],
        );
        return Ok(());
    }
    let [
        ir::CounterRemoval {
            player,
            recipients,
            kind,
            amount,
            selection,
        },
    ] = removals
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("several counter removals at once"),
        ));
    };
    if !matches!(player, ir::PlayerRef::AbilityController) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("counters removed by another player"),
        ));
    }
    if let Some(selection) = selection {
        if kind.is_none()
            && let ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))) = amount
            && matches!(&selection.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        {
            return remove_from_chosen(lowering, scope, recipients, selection);
        }
        let (Some(kind), ir::CounterAmount::Count(ir::Count::Exactly(amount))) = (kind, amount)
        else {
            // The choice of kinds or numbers follows the choice of objects.
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("choosing which counters a chosen permanent loses"),
            ));
        };
        return super::chosen_counters::remove(
            lowering, scope, recipients, selection, kind, amount,
        );
    }
    if kind.is_none()
        && let Some(result) = chosen_kinds(lowering, scope, operation, recipients, amount)
    {
        return result;
    }
    if kind.is_none()
        && !scope.paying_cost
        && let Some(result) = chosen_totals(lowering, scope, operation, recipients, amount)
    {
        return result;
    }
    // Rule 608.2d. Ask as this instruction resolves, after target legality
    // is checked. Only numbers the target can actually supply are options.
    if !scope.paying_cost
        && scope.loop_player.is_none()
        && let (
            Some(kind),
            ir::CounterAmount::Count(ir::Count::UpTo(ir::Expr::Constant(limit))),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })),
        ) = (kind, amount, recipients)
        && (1..=i64::from(vizier_rules::NUMBER_RANGE_MAX)).contains(limit)
    {
        let target = permanent_target(lowering, scope, operation, slot.0, *index)?;
        let counter =
            lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
        let tag = scope.emitter.constant(counter.runtime_tag());
        mark_count_query(scope);
        let available = present(scope, target, tag);
        let limit = scope.emitter.constant(*limit);
        let most = super::smaller_number(scope, available, limit);
        let chosen = super::counted_number(scope, most);
        let delta = negate(scope, chosen);
        change(scope, target, tag, delta);
        keep_receipt(scope, delta);
        return Ok(());
    }
    let missing = match (kind, amount) {
        (Some(kind), ir::CounterAmount::Count(ir::Count::Exactly(amount))) => {
            return remove_number(lowering, scope, recipients, kind, amount);
        }
        (Some(kind), ir::CounterAmount::All) => {
            return remove_one_kind(lowering, scope, operation, recipients, kind);
        }
        (None, ir::CounterAmount::All) => {
            return remove_every_kind(lowering, scope, operation, recipients);
        }
        // Rule 608.2d: the instructed player makes these choices while the
        // instruction resolves, and no decision here asks for them.
        (None, ir::CounterAmount::Count(_) | ir::CounterAmount::AmongThem(_)) => {
            "choosing which counters to remove"
        }
        (
            Some(_),
            ir::CounterAmount::Count(
                ir::Count::UpTo(_)
                | ir::Count::AnyNumber
                | ir::Count::All
                | ir::Count::AtLeast(_)
                | ir::Count::AsManyAsCan(_)
                | ir::Count::PerPlayer { .. }
                | ir::Count::Between { .. },
            ),
        ) => "choosing how many counters to remove",
        (Some(_), ir::CounterAmount::AmongThem(_)) => "distributed counter removal",
    };
    Err(lowering.refuse("Operation", operation, NodeCapability::Engine(missing)))
}

/// A number for each kind of each permanent, where the printed count is no
/// small constant or several permanents can lose counters. `None` is another
/// removal.
fn chosen_totals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
    amount: &ir::CounterAmount,
) -> Option<Lowered<()>> {
    let count = match amount {
        ir::CounterAmount::Count(count) | ir::CounterAmount::AmongThem(count) => count,
        ir::CounterAmount::All => return None,
    };
    if !matches!(
        recipients,
        ir::Recipients::Objects(
            ir::ObjectSet::One(ir::ObjectRef::Target { .. }) | ir::ObjectSet::Zone { .. }
        )
    ) {
        return None;
    }
    let holders = match super::counter_totals::holders(lowering, scope, operation, recipients) {
        Ok(holders) => holders,
        Err(refused) => return Some(Err(refused)),
    };
    let bounds = super::counter_totals::bounds(lowering, scope, count)?;
    Some(bounds.map(|bounds| super::counter_totals::remove(scope, holders, bounds)))
}

/// The most removals whose kinds are chosen one by one.
const MOST_CHOSEN_REMOVALS: i64 = 7;

/// "Remove a counter from target permanent", "remove up to three counters":
/// the controller chooses the kind of each counter as the instruction
/// resolves (rules 122.1 and 608.2d), and each is removed before the next
/// choice. "Up to" first asks the number. A permanent with fewer counters
/// loses what it has (rule 609.3). `None` is another removal.
///
/// Work: one choice and one removal for each counter, at most
/// `MOST_CHOSEN_REMOVALS`.
fn chosen_kinds(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
    amount: &ir::CounterAmount,
) -> Option<Lowered<()>> {
    let ir::CounterAmount::Count(count) = amount else {
        return None;
    };
    let (number, up_to) = if let ir::Count::Exactly(ir::Expr::Constant(number)) = count {
        (*number, false)
    } else if let ir::Count::UpTo(ir::Expr::Constant(number)) = count {
        (*number, true)
    } else {
        return None;
    };
    let ir::Recipients::Objects(ir::ObjectSet::One(object)) = recipients else {
        return None;
    };
    if !(1..=MOST_CHOSEN_REMOVALS).contains(&number)
        || scope.loop_player.is_some()
        // A cost of one counter is paid whole, whichever kind the payer
        // names (rule 118.3); the offer tested that one is there.
        || scope.paying_cost && (number != 1 || up_to)
    {
        return None;
    }
    let target = if let ir::ObjectRef::Target { slot, index } = object {
        permanent_target(lowering, scope, operation, slot.0, *index)
    } else if matches!(object, ir::ObjectRef::Source) {
        objects::lower_object(lowering, scope, object)
            .map(|object| objects::as_target(scope, object))
    } else {
        return None;
    };
    Some(target.map(|target| remove_chosen(scope, target, number, up_to)))
}

/// One counter of a kind that the player chooses, from one permanent that
/// the player chooses. Without a candidate nothing is asked (rule 609.3).
fn remove_from_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    selection: &ir::SelectionChoice,
) -> Lowered<()> {
    let chosen = super::chosen_counters::chosen_permanent(lowering, scope, recipients, selection)?;
    let size = scope.emitter.register(ValueType::Int);
    let none = scope.emitter.constant(0);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![chosen],
    });
    scope.emitter.push(Operation::CompareInt {
        out: present,
        comparison: IntegerComparison::GreaterThan,
        left: size,
        right: none,
    });
    let object = scope.emitter.register(ValueType::Object);
    let target = scope.emitter.register(ValueType::Target);
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    scope.emitter.open_block();
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::SoleObject,
        inputs: vec![chosen],
    });
    scope.emitter.push(Operation::AsTarget {
        out: target,
        input: object,
    });
    remove_chosen(scope, target, 1, false);
    let block = scope.emitter.close_block();
    scope.extent = extent;
    scope.emitter.push(Operation::If {
        condition: present,
        then_operations: block,
        else_operations: Vec::new(),
    });
    Ok(())
}

fn remove_chosen(scope: &mut Scope, target: Register, number: i64, up_to: bool) {
    let controller = scope.controller();
    let count = if up_to {
        // The options of one number more are zero to the number.
        let options = u8::try_from(number + 1).unwrap_or(u8::MAX);
        super::super::resolution_choice::ask(scope, controller, options)
    } else {
        scope.emitter.constant(number)
    };
    for place in 0..number {
        let place = scope.emitter.constant(place);
        let tag = choose_kind(scope, target, count, place);
        let delta = scope.emitter.constant(-1);
        change(scope, target, tag, delta);
    }
}

/// The controller chooses one kind of counter on a permanent or a player.
/// It is the choice number `place` of `count`; past the count, or without a
/// counter, nothing is asked and what reads the kind does not run.
pub(in crate::oracle_node) fn choose_kind(
    scope: &mut Scope,
    target: Register,
    count: Register,
    place: Register,
) -> Register {
    let controller = scope.controller();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let kind = scope.emitter.register(ValueType::CounterKind);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::CounterKindsToRemove,
        inputs: vec![target, count, place],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::Choose {
        out: kind,
        player: controller,
        options,
        kind: DecisionKind::CounterKind,
        continuation_slot,
        maximum: 1,
    });
    let tag = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: tag,
        kind: QueryKind::CounterKindTag,
        inputs: vec![kind],
    });
    tag
}

/// A stated number of one kind from each recipient. A removal of more than is
/// there takes what is there (rule 609.3). A group is one batch.
fn remove_number(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    // A group's removals form no single number.
    let single = matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(_))
            | ir::Recipients::Players(ir::PlayerSet::One(_))
    );
    let removed = std::cell::Cell::new(None);
    objects::each_recipient(
        lowering,
        scope,
        recipients,
        |lowering, scope| {
            let delta = if let ir::Expr::Constant(n @ 0..) = amount {
                scope.emitter.constant(-*n)
            } else {
                // A negative result must not turn into a placement.
                let number = lowering.field("amount", |lowering| {
                    super::super::values::nonnegative(lowering, scope, amount)
                })?;
                negate(scope, number)
            };
            Ok((scope.emitter.constant(counter.runtime_tag()), delta))
        },
        |scope, recipient, (tag, delta)| {
            removed.set(Some(delta));
            change(scope, recipient, tag, delta);
        },
    )?;
    if single && let Some(delta) = removed.get() {
        keep_receipt(scope, delta);
    }
    Ok(())
}

/// Let a later instruction read how many counters this one removed. The
/// change stays unobserved unless it does.
fn keep_receipt(scope: &mut Scope, delta: Register) {
    if scope.paying_cost {
        scope.paid_removal = Some(delta);
    } else if let Some(result) = scope.result.filter(|result| *result != u32::MAX) {
        scope.removal = Some(super::super::bindings::CounterRemoval {
            result,
            delta,
            receipt: None,
        });
    }
}

/// Every counter of one kind. Each recipient's count is read at the
/// instruction.
fn remove_one_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
    kind: &oracle_ir::counter::CounterKind,
) -> Lowered<()> {
    mark_count_query(scope);
    let single = match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            if let ir::ObjectRef::Target { slot, index } = object {
                permanent_target(lowering, scope, operation, slot.0, *index)?
            } else if matches!(object, ir::ObjectRef::Source) {
                let source = objects::lower_object(lowering, scope, object)?;
                objects::as_target(scope, source)
            } else {
                // The count query has no value for an object that left.
                return Err(lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("counting the counters of an object that can have left"),
                ));
            }
        }
        ir::Recipients::Players(ir::PlayerSet::One(player)) => {
            let player = super::super::players::lower_player(lowering, scope, player)?;
            objects::as_target(scope, player)
        }
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Targets(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => {
            let counter = vocabulary::counter_kind(lowering, kind)?;
            // No receipt: a number removed from a group is a sum that this
            // program does not form.
            return objects::each_recipient(
                lowering,
                scope,
                recipients,
                |_, scope| Ok(scope.emitter.constant(counter.runtime_tag())),
                |scope, recipient, tag| {
                    remove_present(scope, recipient, tag);
                },
            );
        }
    };
    let counter = vocabulary::counter_kind(lowering, kind)?;
    let tag = scope.emitter.constant(counter.runtime_tag());
    let delta = remove_present(scope, single, tag);
    keep_receipt(scope, delta);
    Ok(())
}

/// Every counter of every kind. The engine action takes one object, so only
/// a recipient that is at most one object is one instruction.
fn remove_every_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
) -> Lowered<()> {
    if !scope.paying_cost
        && scope.result.is_some_and(|result| result != u32::MAX)
        && let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
            recipients
    {
        let holders = super::counter_totals::holders(lowering, scope, operation, recipients)?;
        let target = permanent_target(lowering, scope, operation, slot.0, *index)?;
        super::counter_totals::with_removal_receipt(scope, holders, |scope| {
            remove_all(scope, target);
        });
        return Ok(());
    }
    let target = match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            // Announced targets must still be permanent and uniquely validated.
            // Other singleton references use their own binding owner
            // (including source LKI).
            if let ir::ObjectRef::Target { slot, index } = object {
                permanent_target(lowering, scope, operation, slot.0, *index)?
            } else {
                let object = objects::lower_object(lowering, scope, object)?;
                objects::as_target(scope, object)
            }
        }
        ir::Recipients::Targets(slot) | ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) => {
            let Some(group) = scope.bindings.group(slot.0).filter(|group| group.permanent) else {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("removing all counters from these recipients"),
                ));
            };
            if group.maximum != 1 {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("removing all counters from several targets"),
                ));
            }
            return objects::each_optional(lowering, scope, group.objects, |_, scope, target| {
                remove_all(scope, target);
                Ok(())
            });
        }
        ir::Recipients::Players(_) => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("removing all counters from a player"),
            ));
        }
        // Each member loses its counters in turn. No player acts between
        // them, and state-based actions wait for the whole spell.
        ir::Recipients::Objects(_) => {
            let set = lowering.field("recipients", |lowering| {
                objects::lower_recipients(lowering, scope, recipients)
            })?;
            let objects::Objects::Set(set, maximum) = set else {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("removing all counters from these recipients"),
                ));
            };
            return objects::for_each_selected(lowering, scope, set, maximum, |_, scope, item| {
                remove_all(scope, item);
                Ok(())
            });
        }
        ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("removing all counters from these recipients"),
            ));
        }
    };
    remove_all(scope, target);
    Ok(())
}

pub(super) fn permanent_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    slot: u16,
    index: u16,
) -> Lowered<Register> {
    if let Some(kept) = crate::oracle_node::held_target::permanent(scope, slot) {
        return Ok(objects::as_target(scope, kept));
    }
    scope
        .bindings
        .target(slot, index)
        .filter(|target| target.permanent)
        .map(|target| target.register)
        .ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine(
                    "removing counters from a target that may not be a permanent",
                ),
            )
        })
}

fn remove_all(scope: &mut Scope, target: Register) {
    apply(
        scope,
        ActionKind::RemoveAllCountersFromObject,
        vec![target],
        1,
    );
}

/// Read the recipient's count of one kind and remove exactly that many.
fn remove_present(scope: &mut Scope, recipient: Register, tag: Register) -> Register {
    let count = present(scope, recipient, tag);
    let delta = negate(scope, count);
    change(scope, recipient, tag, delta);
    delta
}

fn mark_count_query(scope: &mut Scope) {
    // Only the resolution cursor commits an earlier counter change before
    // the count is read. The body check refuses a program without it.
    if scope.emitter.changes_counters() {
        scope.counts_after_change = true;
    }
}

fn present(scope: &mut Scope, recipient: Register, tag: Register) -> Register {
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: QueryKind::ObjectCounterCount,
        inputs: vec![recipient, tag],
    });
    count
}

fn negate(scope: &mut Scope, input: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedNegate { out, input });
    out
}

fn change(scope: &mut Scope, recipient: Register, tag: Register, delta: Register) {
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[recipient, tag, delta],
    );
}
