//! Cards that an effect puts onto the battlefield attached to one permanent
//! (rules 301.5e, 303.4h and 303.4i). One action moves the whole set, so the
//! cards enter together, and the engine decides for each card whether it can
//! be attached.
//!
//! The work is linear in the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, Register, ValueType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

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

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: Objects,
    (host, owners_control): (&ir::ObjectRef, bool),
) -> Lowered<()> {
    if !matches!(
        host,
        ir::ObjectRef::Source | ir::ObjectRef::Target { .. } | ir::ObjectRef::EventSubject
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
    let object = if target.value_type == ValueType::Object {
        target
    } else {
        let object = scope.emitter.register(ValueType::Object);
        scope.emitter.push(Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        object
    };
    let owners = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: owners,
        value: owners_control,
    });
    apply(scope, [set, object, owners], bound);
    Ok(())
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
