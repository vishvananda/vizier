//! Rule 608.2d: a counter instruction whose recipients a player chooses as it
//! is performed. The candidates are the permanents that the recipient set
//! keeps, the choice is one `ObjectSelection` and the chosen permanents change
//! in one batch. The work is one pass over the candidates and one over the
//! chosen set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_OBJECTS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation,
    ProposalKind, Register, ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{choose, objects, players, receipt, values, vocabulary};
use super::propose;

/// "Put a +1/+1 counter on a creature you control."
pub(super) fn place(
    lowering: &mut Lowering,
    scope: &mut Scope,
    placement: &ir::CounterPlacement,
    selection: &ir::SelectionChoice,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| {
        vocabulary::counter_kind(lowering, &placement.kind)
    })?;
    let chosen = lowering.field("selection", |lowering| {
        choose_recipients(lowering, scope, &placement.recipients, selection, None)
    })?;
    // The number is read as the counters are put (rule 608.2h).
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, &placement.amount)
    })?;
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    let tag = scope.emitter.constant(counter.runtime_tag());
    // "It gains double strike": a later read names the chosen permanents,
    // also when a replacement changed what was put on them.
    if let Some(result) = scope.result.filter(|result| *result != u32::MAX) {
        scope.named_sets.insert(result, chosen);
    }
    change_each(lowering, scope, chosen, tag, amount)
}

/// "Each player chooses a permanent and puts a counter on it." Each visit
/// chooses for its player, and the counters go on after the last choice (rule
/// 101.4). A permanent that two players chose gets the counters of both.
pub(in crate::oracle_node) fn each_player_places(
    lowering: &mut Lowering,
    scope: &mut Scope,
    visited: players::Visited,
    binding: u32,
    placement: &ir::CounterPlacement,
    selection: &ir::SelectionChoice,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| {
        vocabulary::counter_kind(lowering, &placement.kind)
    })?;
    let Some(set) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "CounterPlacement",
            placement,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let chosen = lowering.field("selection", |lowering| {
            choose_recipients(lowering, scope, &placement.recipients, selection, None)
        });
        scope.loop_player = None;
        let (chosen, _) = chosen?;
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value: chosen,
        });
        Ok(())
    })?;
    let chosen = receipt::load(scope, set, ValueType::ObjectSet);
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, &placement.amount)
    })?;
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    let tag = scope.emitter.constant(counter.runtime_tag());
    change_each(
        lowering,
        scope,
        (chosen, MAXIMUM_BOUNDED_ITEMS),
        tag,
        amount,
    )
}

/// "Remove a lore counter from each of any number of Sagas you control."
/// Only a permanent with such a counter can be chosen.
pub(super) fn remove(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    selection: &ir::SelectionChoice,
    kind: &oracle_ir::counter::CounterKind,
    amount: &ir::Expr,
) -> Lowered<()> {
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    let chosen = lowering.field("selection", |lowering| {
        choose_recipients(lowering, scope, recipients, selection, Some(Some(counter)))
    })?;
    let number = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    let delta = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedNegate {
        out: delta,
        input: number,
    });
    let tag = scope.emitter.constant(counter.runtime_tag());
    // This receipt is defined for one counter from each chosen permanent.
    // Keep the chosen set itself: reselecting the domain after the change
    // would include unchosen permanents and lose the empty choice.
    let result = scope.result.filter(|result| {
        *result != u32::MAX
            && !scope.paying_cost
            && matches!(selection.count, ir::Count::AnyNumber)
            && matches!(amount, ir::Expr::Constant(1))
    });
    let before = result
        .map(|_| super::super::aggregate::counter_sum(scope, chosen.0, Some(counter), chosen.1));
    change_each(lowering, scope, chosen, tag, delta)?;
    if let (Some(result), Some(before)) = (result, before) {
        // The next instruction reads the selected set after the counter changes.
        scope.counts_after_change = true;
        let after = super::super::aggregate::counter_sum(scope, chosen.0, Some(counter), chosen.1);
        let receipt = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtractFloorZero {
            out: receipt,
            left: before,
            right: after,
        });
        scope.removal = Some(super::super::bindings::CounterRemoval {
            result,
            delta,
            receipt: Some(receipt),
        });
    }
    Ok(())
}

/// "Remove a counter from a permanent you control": the player chooses one
/// permanent that has a counter, then the kind of the counter (rules 122.1
/// and 608.2d).
pub(super) fn chosen_permanent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    selection: &ir::SelectionChoice,
) -> Lowered<Register> {
    lowering
        .field("selection", |lowering| {
            choose_recipients(lowering, scope, recipients, selection, Some(None))
        })
        .map(|(chosen, _)| chosen)
}

/// Whether each member of the set is a permanent: a set of the battlefield,
/// an announced group of permanent targets, or the cards that an earlier move
/// put onto the battlefield.
fn permanents(scope: &Scope, set: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Targets(slot) = set {
        return scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent);
    }
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = set
    {
        return receipt::destination(scope, result.0)
            == Some(vizier_rules::RegionKind::Battlefield);
    }
    matches!(
        set,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    ..
                },
            ..
        }
    )
}

fn outside<T>(lowering: &mut Lowering, selection: &ir::SelectionChoice) -> Lowered<T> {
    Err(lowering.refuse(
        "SelectionChoice",
        selection,
        NodeCapability::Engine("a chosen counter recipient outside the battlefield"),
    ))
}

/// The chosen permanents, and how many there can be. `held` keeps the
/// permanents with a counter of the kind, or with any counter.
#[expect(
    clippy::option_option,
    reason = "no test, a counter of any kind, or a counter of one kind"
)]
fn choose_recipients(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
    selection: &ir::SelectionChoice,
    held: Option<Option<crate::CounterKind>>,
) -> Lowered<(Register, u16)> {
    let ir::Recipients::Objects(set) = recipients else {
        return outside(lowering, selection);
    };
    if !permanents(scope, set) {
        return outside(lowering, selection);
    }
    // The second value says whether the choice must take that many.
    let (number, required) = match &selection.count {
        ir::Count::Exactly(number) | ir::Count::AsManyAsCan(number) => (Some(number), true),
        ir::Count::UpTo(number) => (Some(number), false),
        ir::Count::AnyNumber => (None, false),
        ir::Count::AtLeast(_)
        | ir::Count::All
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. } => {
            return Err(lowering.refuse(
                "SelectionChoice",
                selection,
                NodeCapability::Engine(
                    "a chosen set with a lower bound or a bound for each player",
                ),
            ));
        }
    };
    let chooser = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, &selection.player)
    });
    let domain = lowering.field("recipients", |lowering| {
        objects::lower_objects(lowering, scope, set)
    });
    let chooser = chooser?;
    let objects::Objects::Set(mut domain, bound) = domain? else {
        return Err(lowering.refuse(
            "SelectionChoice",
            selection,
            NodeCapability::Engine("a chosen counter recipient outside the battlefield"),
        ));
    };
    if let Some(kind) = held {
        let held = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::SelectMatching {
            out: held,
            objects: domain,
            predicate: ObjectPredicate::CounterCount {
                kind,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
                value: 1,
            },
            inputs: Vec::new(),
            maximum: bound,
        });
        domain = held;
    }
    let (count, maximum) = match number {
        Some(ir::Expr::Constant(number)) => {
            let Some(number) = u16::try_from(*number)
                .ok()
                .filter(|number| (1..=MAXIMUM_BOUNDED_ITEMS).contains(number))
            else {
                return Err(lowering.refuse(
                    "SelectionChoice",
                    selection,
                    NodeCapability::Engine("a chosen set outside the item bound"),
                ));
            };
            (scope.emitter.constant(i64::from(number)), number)
        }
        Some(number) => (
            lowering.field("count", |lowering| {
                values::nonnegative(lowering, scope, number)
            })?,
            MAXIMUM_BOUNDED_ITEMS,
        ),
        None => (
            scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS)),
            MAXIMUM_BOUNDED_ITEMS,
        ),
    };
    let chosen = choose::select_counted(scope, chooser, domain, count, required);
    Ok((chosen, maximum))
}

fn change_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (chosen, maximum): (Register, u16),
    tag: Register,
    amount: Register,
) -> Lowered<()> {
    objects::Objects::Set(chosen, maximum).each(lowering, scope, |_, scope, recipient| {
        propose(
            scope,
            ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[recipient, tag, amount],
        );
        Ok(())
    })
}
