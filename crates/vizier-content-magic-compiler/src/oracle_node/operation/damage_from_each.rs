//! Rules 120.2b and 608.2h: each of several permanents deals damage equal to
//! its power. The powers are read before any damage, and the damage is one
//! event. The engine reads each dealer once.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Register, ValueType};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::{object_refs, objects, players};
use super::apply;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    sources: &ir::ObjectSet,
    recipients: &ir::Recipients,
    amount: &ir::Expr,
) -> Lowered<()> {
    if !matches!(
        amount,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Affected,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        }
    ) {
        return Err(gap(
            lowering,
            operation,
            "damage from each source other than its power",
        ));
    }
    if !present(sources) {
        return Err(gap(
            lowering,
            operation,
            "damage from sources that can have left the battlefield",
        ));
    }
    let themselves = matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Affected))
    );
    let recipient = if themselves {
        None
    } else {
        Some(lowering.field("recipients", |lowering| {
            one_recipient(lowering, scope, operation, recipients)
        })?)
    };
    let dealers = lowering.field("sources", |lowering| {
        objects::lower_objects(lowering, scope, sources)
    })?;
    let (dealers, bound) = match dealers {
        objects::Objects::Set(set, bound) => (set, bound),
        objects::Objects::One(object) => {
            let object = object_refs::object_of(scope, object);
            let set = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.push(vizier_rules::Operation::AsObjectSet {
                out: set,
                input: object,
            });
            (set, 1)
        }
    };
    // Power is read when the action runs, after any earlier instruction.
    let bound = bound.min(MAXIMUM_BOUNDED_ITEMS);
    match recipient {
        Some(recipient) => apply(
            scope,
            ActionKind::ApplySourcePowerDamageToTarget,
            vec![dealers, recipient],
            bound,
        ),
        None => apply(
            scope,
            ActionKind::ApplyObjectPowerDamageToSelf,
            vec![dealers],
            bound,
        ),
    }
    Ok(())
}

/// Whether every member is a permanent as the instruction reads it: the
/// objects of the battlefield, or legal targets.
fn present(sources: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Union(parts) = sources {
        return parts.iter().all(present);
    }
    matches!(
        sources,
        ir::ObjectSet::Targets(_)
            | ir::ObjectSet::One(ir::ObjectRef::Target { .. })
            | ir::ObjectSet::Zone {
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

fn one_recipient(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    recipients: &ir::Recipients,
) -> Lowered<Register> {
    let recipient = match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(object)) => {
            if let ir::ObjectRef::Target { slot, index } = object
                && !scope
                    .bindings
                    .target(slot.0, *index)
                    .is_some_and(|target| target.permanent)
            {
                return Err(gap(
                    lowering,
                    operation,
                    "damage from each source to a target that can be a player",
                ));
            }
            objects::lower_object(lowering, scope, object)?
        }
        ir::Recipients::Players(ir::PlayerSet::One(player)) => {
            players::lower_player(lowering, scope, player)?
        }
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Targets(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => {
            return Err(gap(
                lowering,
                operation,
                "damage from each source to several recipients",
            ));
        }
    };
    Ok(objects::as_target(scope, recipient))
}

fn gap(lowering: &mut Lowering, operation: &ir::Operation, missing: &'static str) -> Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}
