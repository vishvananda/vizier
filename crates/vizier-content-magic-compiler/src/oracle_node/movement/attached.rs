//! Cards that an effect puts onto the battlefield attached to one permanent
//! (rules 301.5e, 303.4h and 303.4i). One action moves the whole set, so the
//! cards enter together, and the engine decides for each card whether it can
//! be attached.
//!
//! The work is linear in the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, IntegerComparison, IterationAuthority, Operation, QueryKind, Register,
    ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability, same_ir};
use super::super::objects::Objects;

/// The description of the hosts that an arrival leaves to a choice, when being
/// attached to one of them is the whole entry state, and whether the cards
/// enter under their owner's control.
pub(super) fn described_host(
    destination: &ir::MovementDestination,
) -> Option<(&ir::ObjectFilter, bool)> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    let [ir::BattlefieldState::AttachedToChosen(filter)] = arrival.states.as_slice() else {
        return None;
    };
    if arrival.controller.is_some() || arrival.tapped || !arrival.counters.is_empty() {
        return None;
    }
    Some((filter, super::arrival::under_owner(controller)?))
}

/// The set without its test that a card could enchant one of the described
/// hosts. The arrival states it again: a card that can be attached to none
/// of them stays where it is (rules 303.4g and 303.4i).
///
/// Work: one visit of each member of the filter.
pub(super) fn without_host_test(
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<ir::ObjectSet> {
    let (host, _) = described_host(destination)?;
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return None;
    };
    let hosts = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::CouldEnchant(set)
            if matches!(set.as_ref(), ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            } if same_ir(filter, host)))
    };
    let rest: Vec<_> = parts.iter().filter(|part| !hosts(part)).cloned().gather();
    (rest.len() < parts.len()).then(|| ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter: ir::ObjectFilter::AllOf(rest),
    })
}

/// The hosts are the permanents of the description as the cards enter.
pub(super) fn to_described(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Objects,
    (filter, owners_control): (&ir::ObjectFilter, bool),
) -> Lowered<()> {
    let described = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: filter.clone(),
    };
    let (hosts, _) =
        super::super::objects::lower_objects(lowering, scope, &described)?.into_set(scope);
    let (set, bound) = objects.into_set(scope);
    scope.emitter.require(Capability::StateQuery);
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::AttachedEntryAmongSet));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::AttachedEntryAmongSet,
        inputs: vec![set, hosts, owners],
        continuation_slot: None,
        item_bound: bound,
    });
    Ok(())
}

/// The permanent that an arrival names, when being attached to it is the whole
/// entry state.
pub(super) fn host(destination: &ir::MovementDestination) -> Option<(&ir::ObjectRef, bool)> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    let [ir::BattlefieldState::AttachedTo(host)] = arrival.states.as_slice() else {
        return None;
    };
    if arrival.controller.is_some() || arrival.tapped || !arrival.counters.is_empty() {
        return None;
    }
    Some((host, super::arrival::under_owner(controller)?))
}

/// Whether the arrival names the permanent that the cards are attached to.
pub(in crate::oracle_node) fn attaches(destination: &ir::MovementDestination) -> bool {
    host(destination).is_some()
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Objects,
    (host, owners_control): (&ir::ObjectRef, bool),
) -> Lowered<()> {
    // The card that the earlier instruction moved, which is no permanent.
    if let ir::ObjectRef::Result { result, .. } = host
        && let Some(&card) = scope.battlefield_transition_producers.get(&result.0)
        && (scope.bindings.card_targets.contains(&card)
            || scope.bindings.controller_graveyard_targets.contains(&card)
            || scope.bindings.returnable_creatures.contains(&card))
        && let Some(hosts) = super::super::result_objects::one(scope, host)
    {
        to_each(scope, objects, (hosts, card), owners_control);
        return Ok(());
    }
    if !matches!(
        host,
        ir::ObjectRef::Source
            | ir::ObjectRef::Target { .. }
            | ir::ObjectRef::EventSubject
            | ir::ObjectRef::Result { .. }
    ) {
        return Err(lowering.refuse(
            "ObjectRef",
            host,
            NodeCapability::Engine("entry attached to this host"),
        ));
    }
    let target = super::super::objects::lower_object(lowering, scope, host)?;
    let (set, bound) = objects.into_set(scope);
    scope.emitter.require(Capability::StateQuery);
    let object = target_object(scope, target);
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    apply(scope, [set, object, owners], bound);
    Ok(())
}

/// "Attached to that creature": the permanent that an earlier instruction
/// made. `hosts` holds at most one. With none the host is undefined (rules
/// 301.5e and 303.4i): an Equipment enters unattached and an Aura stays. The
/// card that did not become that permanent stands for that host.
fn to_each(
    scope: &mut Scope,
    objects: Objects,
    (hosts, card): (Register, Register),
    owners_control: bool,
) {
    let (set, bound) = objects.into_set(scope);
    scope.emitter.require(Capability::StateQuery);
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    let host = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    apply(scope, [set, host, owners], bound);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: hosts,
        item: host,
        maximum: 1,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    let size = super::super::values::query_int(scope, QueryKind::ObjectSetSize, hosts);
    let none = scope.emitter.constant(0);
    let undefined = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: undefined,
        left: size,
        right: none,
        comparison: IntegerComparison::Equal,
    });
    scope.emitter.open_block();
    let card = target_object(scope, card);
    apply(scope, [set, card, owners], bound);
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: undefined,
        then_operations,
        else_operations: Vec::new(),
    });
}

/// The object that a target value names.
fn target_object(scope: &mut Scope, target: Register) -> Register {
    if target.value_type == ValueType::Object {
        return target;
    }
    scope.emitter.require(Capability::StateQuery);
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    object
}

/// "Put an Aura card from your hand onto the battlefield attached to it":
/// only a card that can be attached is offered, so the move that is chosen is
/// made (rule 303.4i). `None` when the arrival names no host.
pub(in crate::oracle_node) fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    destination: &ir::MovementDestination,
    cards: Register,
) -> Option<Lowered<Register>> {
    let (host, _) = host(destination)?;
    // The host is read as a set, which is empty when the permanent left
    // before this resolution could name it (rule 303.4i).
    let host = ir::ObjectSet::One(host.clone());
    Some(
        super::super::objects::counted_set(lowering, scope, &host).map(|host| {
            let out = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.push(Operation::Query {
                out,
                kind: QueryKind::AttachableToHost,
                inputs: vec![cards, host],
            });
            out
        }),
    )
}

fn apply(scope: &mut Scope, inputs: [Register; 3], bound: u16) {
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::AttachedEntry));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::AttachedEntry,
        inputs: inputs.to_vec(),
        continuation_slot: None,
        item_bound: bound,
    });
}
