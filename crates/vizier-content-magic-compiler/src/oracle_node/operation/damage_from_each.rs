//! Rules 120.2b and 608.2h: each of several permanents deals damage, equal to
//! its power or a printed amount. The powers are read before any damage, and
//! the damage is one event. The engine reads each dealer once.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register,
    ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::{aggregate, object_refs, objects, players, values};
use super::apply;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    sources: &ir::ObjectSet,
    recipients: &ir::Recipients,
    amount: &ir::Expr,
) -> Lowered<()> {
    // Each dealer's own power, or one amount for all of them: a printed
    // number, or a value that an earlier instruction named.
    let named = matches!(amount, ir::Expr::BoundValue(_));
    let printed = if let ir::Expr::Constant(printed @ 1..) = amount {
        Some(*printed)
    } else if named
        || matches!(
            amount,
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Affected,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            }
        )
    {
        None
    } else {
        return Err(gap(
            lowering,
            operation,
            "damage from each source other than its power",
        ));
    };
    if !present(sources) && !unmoved_note(scope, sources) {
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
    if themselves && (printed.is_some() || named) {
        return Err(gap(
            lowering,
            operation,
            "damage from each source to itself other than its power",
        ));
    }
    // "Each creature deals 1 damage to its controller" (rule 120.2b).
    let to_controllers = matches!(
        recipients,
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)))
            if matches!(object.as_ref(), ir::ObjectRef::Affected)
    );
    if to_controllers && printed.is_none() && !named {
        return Err(gap(
            lowering,
            operation,
            "damage from each source to its controller equal to its power",
        ));
    }
    // "Up to one target": the loop runs once for a legal target and not at
    // all without one, so the damage stays one event (rule 608.2b).
    let announced = match recipients {
        ir::Recipients::Targets(slot) | ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) => {
            scope
                .bindings
                .group(slot.0)
                .filter(|group| group.maximum == 1)
        }
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => None,
    };
    let recipient = if themselves || to_controllers || announced.is_some() {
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
            scope.emitter.push(Operation::AsObjectSet {
                out: set,
                input: object,
            });
            (set, 1)
        }
    };
    // Power is read when the action runs, after any earlier instruction.
    let bound = bound.min(MAXIMUM_BOUNDED_ITEMS);
    let amount = if named {
        Some(lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, amount)
        })?)
    } else {
        printed.map(|printed| scope.emitter.constant(printed))
    };
    if let Some(group) = announced {
        let item = scope.emitter.register(ValueType::Target);
        scope.emitter.open_block();
        to_one(scope, dealers, item, amount, bound);
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::ForEach {
            collection: group.targets,
            item,
            maximum: group.maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        });
        return Ok(());
    }
    if to_controllers {
        if let Some(amount) = amount {
            apply(
                scope,
                ActionKind::ApplySourceAmountDamageToController,
                vec![dealers, amount],
                bound,
            );
        }
        return Ok(());
    }
    match recipient {
        Some(recipient) => to_one(scope, dealers, recipient, amount, bound),
        None => apply(
            scope,
            ActionKind::ApplyObjectPowerDamageToSelf,
            vec![dealers],
            bound,
        ),
    }
    Ok(())
}

fn to_one(
    scope: &mut Scope,
    dealers: Register,
    recipient: Register,
    amount: Option<Register>,
    bound: u16,
) {
    match amount {
        Some(amount) => apply(
            scope,
            ActionKind::ApplySourceAmountDamageToTarget,
            vec![dealers, recipient, amount],
            bound,
        ),
        None => apply(
            scope,
            ActionKind::ApplySourcePowerDamageToTarget,
            vec![dealers, recipient],
            bound,
        ),
    }
}

/// Permanents that an earlier instruction named, with nothing but damage
/// since. No state-based action comes between the instructions of one
/// resolution (rule 704.4), so each one is still on the battlefield.
fn unmoved_note(scope: &Scope, sources: &ir::ObjectSet) -> bool {
    // A token that this resolution created is on the battlefield too.
    let held = matches!(sources, ir::ObjectSet::Created(_))
        || matches!(
            sources,
            ir::ObjectSet::Recorded(result) if scope.chosen_results.contains(&result.0)
        );
    held && scope.emitter.effects().all(moves_nothing)
}

/// Whether the operation can put no object into another zone.
fn moves_nothing(operation: &Operation) -> bool {
    if let Operation::Simultaneous { operations, .. } | Operation::ForEach { operations, .. } =
        operation
    {
        return operations.iter().all(moves_nothing);
    }
    aggregate::leaves_region_reads(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )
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
        // An announced target of one, which can be a player, takes it all.
        ir::Recipients::Targets(slot) => match scope.bindings.sole_target(slot.0) {
            Some(target) if target.register.value_type == ValueType::Target => target.register,
            Some(_) | None => {
                return Err(gap(
                    lowering,
                    operation,
                    "damage from each source to several recipients",
                ));
            }
        },
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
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
