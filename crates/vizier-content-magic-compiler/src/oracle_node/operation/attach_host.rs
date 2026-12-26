//! "Attach it to a creature you control": the actor chooses one host of a
//! set as the ability resolves (rule 608.2d). Only a host that can take each
//! of the attachments is offered (rules 301.5c, 303.4c and 701.3a).
//!
//! Work: a constant number of operations; the offer reads each pair of a host
//! and an attachment once.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Register, SelectorKind, ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{choose, objects, players};
use super::apply;

/// The attachments are these objects.
pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    attachments: &ir::ObjectSet,
    hosts: &ir::ObjectSet,
    operation: &ir::Operation,
) -> Lowered<()> {
    let chooser = chooser(lowering, scope, actor, operation)?;
    let (set, maximum) = lowering.field("attachments", |lowering| {
        super::attach::object_set(lowering, scope, attachments)
    })?;
    choose_host(lowering, scope, chooser, (set, maximum), hosts)
}

/// The actor first chooses the attachments, then their one host.
pub(super) fn choose_both(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    (attachments, count): (&ir::ObjectSet, &ir::Count),
    hosts: &ir::ObjectSet,
    (may, operation): (bool, &ir::Operation),
) -> Lowered<()> {
    let one = matches!(
        count,
        ir::Count::Exactly(ir::Expr::Constant(1)) | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
    );
    if !one {
        return Err(lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("several chosen attachments for a chosen host"),
        ));
    }
    let chooser = chooser(lowering, scope, actor, operation)?;
    let (candidates, _) = lowering.field("attachments", |lowering| {
        super::attach::object_set(lowering, scope, attachments)
    })?;
    let set = choose::select(scope, chooser, candidates, 1, !may);
    choose_host(lowering, scope, chooser, (set, 1), hosts)
}

fn chooser(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    operation: &ir::Operation,
) -> Lowered<Register> {
    let ir::PlayerSet::One(actor) = actor else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("an attachment choice by a set of players"),
        ));
    };
    lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    })
}

fn choose_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    chooser: Register,
    (set, maximum): (Register, u16),
    hosts: &ir::ObjectSet,
) -> Lowered<()> {
    let (domain, _) = lowering.field("hosts", |lowering| {
        super::attach::object_set(lowering, scope, hosts)
    })?;
    let able = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: able,
        selector: SelectorKind::ObjectsInSetAbleToHost,
        inputs: vec![domain, set],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let host = choose::select(scope, chooser, able, 1, true);
    // No host was offered: nothing is attached.
    let host = super::super::object_refs::sole(scope, host);
    let host = objects::as_target(scope, host);
    apply(scope, ActionKind::AttachObjects, vec![set, host], maximum);
    Ok(())
}
