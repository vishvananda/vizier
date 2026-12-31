//! Owner of `Attach`, `AttachChosen` and `AttachEach`: an effect attaches
//! objects to one object or player (rule 701.3).
//!
//! The resolving source attaches itself with its own action. Every other set
//! of objects uses one action on the set. The engine does nothing for a member
//! that cannot be attached to the host or is already on it (rules 701.3a and
//! 701.3b). A choice of the attachments is one joint choice of the actor, made
//! as the ability resolves (rule 608.2d).
//!
//! For each created token, a separate choice may attach one Equipment
//! to it. That instruction takes one bounded visit per actual token.
//! Other instructions take a constant number of operations.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, ChoosingPlayers, MAXIMUM_BOUNDED_ITEMS, Register};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::each_player_choice::{self, CountBound};
use super::super::{objects, players, reattach, reversible_aura};
use super::{apply, attach_host};

mod per_token;

/// `Attach`: these objects move to this host.
pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    attachments: &ir::ObjectSet,
    host: &ir::ObjectRef,
) -> Lowered<()> {
    if let Some(choice) = scope.target_reattachment {
        return reattach::attach_target(lowering, scope, operation, attachments, host, choice);
    }
    if !matches!(attachments, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        if scope.aura_change.is_some() {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("expected Aura attachment"),
            ));
        }
        let set = lowering.field("attachments", |lowering| {
            object_set(lowering, scope, attachments)
        });
        let host = lowering.field("host", |lowering| host_object(lowering, scope, host));
        let ((set, maximum), host) = (set?, host?);
        apply(scope, ActionKind::AttachObjects, vec![set, host], maximum);
        return Ok(());
    }
    if let Some(reattach::Reattachment::Selected { result, damage }) = scope.reattachment {
        return lowering.field("host", |lowering| {
            reattach::attach(lowering, scope, host, result, damage)
        });
    }
    let host = lowering.field("host", |lowering| host_object(lowering, scope, host))?;
    if let Some(pending) = scope.aura_change.take() {
        return reversible_aura::attach(lowering, scope, operation, host, *pending);
    }
    apply(scope, ActionKind::AttachSourceToTarget, vec![host], 1);
    Ok(())
}

/// The host as the target value of the action. An object that left its zone
/// is a new object, so nothing is attached to it (rule 400.7).
fn host_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    host: &ir::ObjectRef,
) -> Lowered<Register> {
    let register = objects::lower_object(lowering, scope, host)?;
    Ok(objects::as_target(scope, register))
}

/// The attachments as one set, with the most members it can have.
pub(super) fn object_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    attachments: &ir::ObjectSet,
) -> Lowered<(Register, u16)> {
    Ok(objects::lower_objects(lowering, scope, attachments)?.into_set(scope))
}

/// The one host that an instruction names, if it names one.
enum Host<'a> {
    Object(&'a ir::ObjectRef),
    Target(ir::ObjectRef),
    Player(&'a ir::PlayerRef),
}

fn lower_host(lowering: &mut Lowering, scope: &mut Scope, host: &Host<'_>) -> Lowered<Register> {
    lowering.field("hosts", |lowering| match host {
        Host::Object(object) => host_object(lowering, scope, object),
        Host::Target(object) => host_object(lowering, scope, object),
        Host::Player(player) => {
            let player = players::lower_player(lowering, scope, player)?;
            Ok(objects::as_target(scope, player))
        }
    })
}

/// A host that the actor chooses among players, or beside a number of
/// attachments that is chosen for no single host.
fn host_choice(
    lowering: &mut Lowering,
    operation: &ir::Operation,
) -> super::super::context::Refused {
    lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("choice of the attachment host"),
    )
}

/// `AttachChosen`: the actor chooses which of the attachments move.
pub(super) fn chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    may: bool,
) -> Lowered<()> {
    let ir::Operation::AttachChosen {
        actor,
        attachments,
        count,
        hosts,
    } = operation
    else {
        unreachable!("the caller selects AttachChosen");
    };
    let ir::ObjectSet::One(host) = hosts else {
        let attachments = (attachments, count);
        return attach_host::choose_both(
            lowering,
            scope,
            actor,
            attachments,
            hosts,
            (may, operation),
        );
    };
    let choice = Choice {
        actor,
        attachments,
        count,
        host: Host::Object(host),
        may,
    };
    choose_and_attach(lowering, scope, operation, &choice)
}

/// `AttachEach`: as `Attach` or `AttachChosen` when one host takes them all.
pub(super) fn each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    may: bool,
) -> Lowered<()> {
    let ir::Operation::AttachEach {
        actor,
        attachments,
        count,
        hosts,
        each_host,
    } = operation
    else {
        unreachable!("the caller selects AttachEach");
    };
    if *each_host {
        if let Some(result) = per_token::lower(lowering, scope, operation) {
            return result;
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a choice for each attachment host"),
        ));
    }
    let Some(host) = single_host(scope, hosts) else {
        if let (ir::Recipients::Objects(hosts), None) = (hosts, count) {
            return attach_host::attach(lowering, scope, actor, attachments, hosts, operation);
        }
        return Err(host_choice(lowering, operation));
    };
    if let Some(count) = count {
        let choice = Choice {
            actor,
            attachments,
            count,
            host,
            may,
        };
        return choose_and_attach(lowering, scope, operation, &choice);
    }
    let set = lowering.field("attachments", |lowering| {
        object_set(lowering, scope, attachments)
    });
    let host = lower_host(lowering, scope, &host);
    let ((set, maximum), host) = (set?, host?);
    apply(scope, ActionKind::AttachObjects, vec![set, host], maximum);
    Ok(())
}

fn single_host<'a>(scope: &Scope, hosts: &'a ir::Recipients) -> Option<Host<'a>> {
    let target = |slot: u16, index| {
        Host::Target(ir::ObjectRef::Target {
            slot: ir::TargetSlot(slot),
            index,
        })
    };
    match hosts {
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => Some(Host::Object(object)),
        ir::Recipients::Players(ir::PlayerSet::One(player)) => Some(Host::Player(player)),
        ir::Recipients::Target { slot, index } => Some(target(slot.0, *index)),
        ir::Recipients::Targets(slot) => scope
            .bindings
            .target(slot.0, 1)
            .is_none()
            .then(|| target(slot.0, 0)),
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => None,
    }
}

/// "You may attach": the choice of the attachments carries the option in its
/// bounds, because a branch cannot hold the choice. `None` when the body is not
/// such a choice by the decider.
pub(in crate::oracle_node) fn optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    if let ir::Operation::AttachChosen {
        actor: ir::PlayerSet::One(actor),
        ..
    } = operation
        && same_player(actor, decider)
    {
        return Some(chosen(lowering, scope, operation, true));
    }
    if let ir::Operation::AttachEach {
        actor: ir::PlayerSet::One(actor),
        count: Some(_),
        each_host: false,
        ..
    } = operation
        && same_player(actor, decider)
    {
        return Some(each(lowering, scope, operation, true));
    }
    None
}

fn same_player(left: &ir::PlayerRef, right: &ir::PlayerRef) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

/// The joint choice asks each controller about its own permanents. The actor
/// alone chooses only when every candidate is one the actor controls.
fn controls_candidates(attachments: &ir::ObjectSet, actor: &ir::PlayerRef) -> bool {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
        ..
    } = attachments
    else {
        return false;
    };
    let controlled = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player))
            if same_player(player, actor))
    };
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(controlled)
    } else {
        controlled(filter)
    }
}

/// The operands of a choice of attachments for one host.
struct Choice<'a> {
    actor: &'a ir::PlayerSet,
    attachments: &'a ir::ObjectSet,
    count: &'a ir::Count,
    host: Host<'a>,
    may: bool,
}

fn choose_and_attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &Choice<'_>,
) -> Lowered<()> {
    let &Choice {
        actor,
        attachments,
        count,
        ref host,
        may,
    } = choice;
    let ir::PlayerSet::One(actor) = actor else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("an attachment choice by a set of players"),
        ));
    };
    // The recipient finds the choice in the program of the ability itself,
    // which is not the program of a later mode.
    let gap = if scope.resolution == Resolution::Other {
        Some("modal object choice")
    } else if scope.optional_resolution || scope.payment.is_some() || scope.loop_player.is_some() {
        Some("attachment choice within a sequence")
    } else if each_player_choice::holds_joint_choice(scope) {
        Some("second joint choice")
    } else if !controls_candidates(attachments, actor) {
        Some("a choice among permanents of several controllers")
    } else {
        None
    };
    if let Some(gap) = gap {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    let Some((minimum, maximum)) = each_player_choice::count_bounds(count) else {
        return Err(lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("a different count for each chooser"),
        ));
    };
    // "You may" is a choice of none. An exact number above one is all or
    // nothing, which the bounds of one choice cannot say.
    let minimum = if may {
        let one = matches!(
            count,
            ir::Count::Exactly(ir::Expr::Constant(1))
                | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
        );
        if !one && !matches!(count, ir::Count::AnyNumber | ir::Count::UpTo(_)) {
            return Err(lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine("an optional exact number of attachments"),
            ));
        }
        CountBound::Fixed(0)
    } else {
        minimum
    };
    let chooser = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    });
    let candidates = lowering.field("attachments", |lowering| {
        object_set(lowering, scope, attachments)
    });
    let host = lower_host(lowering, scope, host);
    let (chooser, (candidates, _), host) = (chooser?, candidates?, host?);
    let bounds = each_player_choice::bound_operands(lowering, scope, minimum, maximum)?;
    let (chosen, _) = each_player_choice::select_by_players_bounded(
        scope,
        chooser,
        ChoosingPlayers::All,
        candidates,
        false,
        bounds,
    );
    apply(
        scope,
        ActionKind::AttachObjects,
        vec![chosen, host],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}
