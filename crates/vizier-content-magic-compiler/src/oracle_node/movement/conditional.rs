//! Cards that enter the battlefield tapped or with counters only when they
//! would satisfy a filter there (rule 614.12). Each test reads the cards
//! before they move, and one action moves the whole set.
//!
//! The work is linear in the set for each clause.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

/// The clauses of an arrival whose whole state is conditional, and whether
/// each card enters under its owner's control.
pub(super) fn clauses(
    destination: &ir::MovementDestination,
) -> Option<(Vec<(&ir::ObjectFilter, &ir::BattlefieldArrival)>, bool)> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || arrival.states.is_empty()
    {
        return None;
    }
    let mut clauses = Vec::with_capacity(arrival.states.len());
    for state in &arrival.states {
        let ir::BattlefieldState::When { filter, entry } = state else {
            return None;
        };
        // A clause gives the tapped status, one counter kind or both.
        if entry.controller.is_some()
            || !entry.states.is_empty()
            || entry.counters.len() > 1
            || (!entry.tapped && entry.counters.is_empty())
        {
            return None;
        }
        clauses.push((filter, entry.as_ref()));
    }
    Some((clauses, super::arrival::under_owner(controller)?))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Objects,
    (clauses, owners_control): (Vec<(&ir::ObjectFilter, &ir::BattlefieldArrival)>, bool),
) -> Lowered<()> {
    let (set, bound) = objects.into_set(scope);
    let mut groups = Vec::new();
    for (filter, entry) in clauses {
        let printed = filter;
        let filtered = super::super::filter::lower_performed(lowering, scope, printed)?;
        let (Some(predicate), None) = (filtered.predicate, filtered.zone) else {
            return Err(lowering.refuse(
                "ObjectFilter",
                printed,
                NodeCapability::Engine("entry state by this filter"),
            ));
        };
        let inputs = super::super::filter::registers(lowering, scope, filtered.inputs)?;
        let members = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::SelectEntering {
            out: members,
            objects: set,
            predicate,
            inputs,
            maximum: bound,
            owners_control,
        });
        if entry.tapped {
            groups.push(members);
        }
        if let Some(counter) = super::arrival::counter_entry(lowering, scope, &entry.counters) {
            let (kind, amount) = counter?;
            let kind = scope.emitter.constant(kind);
            groups.extend([members, kind, amount]);
        }
    }
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    let mut inputs = vec![set, owners];
    inputs.extend(groups);
    apply(scope, inputs, bound);
    Ok(())
}

/// The counter kinds of an arrival with more than one kind and no other
/// state, and whether the cards enter under their owner's control.
pub(super) fn counted(
    destination: &ir::MovementDestination,
) -> Option<(&ir::BattlefieldArrival, bool)> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if arrival.controller.is_some()
        || arrival.tapped
        || arrival.counters.len() < 2
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some((arrival, super::arrival::under_owner(controller)?))
}

/// Every card of the set enters with each kind, in the one move (rule 122.6).
pub(super) fn lower_counted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Objects,
    (arrival, owners_control): (&ir::BattlefieldArrival, bool),
) -> Lowered<()> {
    let (set, bound) = objects.into_set(scope);
    let mut groups = Vec::with_capacity(arrival.counters.len() * 3);
    // A keyword counter gives the keyword that it names (rule 122.1b), which
    // the catalog of this card has to hold.
    for (kind, _) in &arrival.counters {
        let kind = super::super::vocabulary::counter_kind(lowering, kind)?;
        scope
            .keywords
            .extend(crate::GrantedKeyword::from_counter(kind));
    }
    for counter in arrival.counters.chunks(1) {
        if let Some(counter) = super::arrival::counter_entry(lowering, scope, counter) {
            let (kind, amount) = counter?;
            let kind = scope.emitter.constant(kind);
            groups.extend([set, kind, amount]);
        }
    }
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    let mut inputs = vec![set, owners];
    inputs.extend(groups);
    apply(scope, inputs, bound);
    Ok(())
}

fn apply(scope: &mut Scope, inputs: Vec<Register>, bound: u16) {
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.require(Capability::CounterChangeProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ConditionalEntry));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ConditionalEntry,
        inputs,
        continuation_slot: None,
        item_bound: bound,
    });
}
