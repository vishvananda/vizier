//! The intervening "if" of a delayed trigger that asks whether the objects
//! that it holds are still where the creator put them, such as "if any of
//! those cards remain exiled" (rules 603.4, 603.7c and 400.7).
//!
//! The trigger holds the objects of one earlier result. An object that left
//! that zone is another object, so the condition does not count it. The
//! condition is a program over the held set: the engine asks it as the step
//! begins and again as the ability would resolve. Work: linear in the set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow;

/// The result whose objects the condition counts, and their zone.
#[derive(Clone, Debug)]
pub(super) struct Presence {
    pub(super) result: u32,
    zone: ir::EventZone,
}

/// Whether the engine can ask for held objects in this zone. A view of
/// another player holds no card of a hand or library, and a graveyard
/// belongs to one player.
fn held_zone(zone: &ir::EventZone) -> bool {
    matches!(zone, ir::EventZone::Battlefield | ir::EventZone::Exile)
}

/// Take the condition of `operation`, lower the trigger without it, and
/// require that one schedule attached it. `None` leaves the operation to the
/// owners that know no condition.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let mut without = operation.clone();
    let ir::Operation::CreateDelayedTrigger { intervening_if, .. } = &mut without else {
        return None;
    };
    let presence = parse(&intervening_if.take()?)?;
    if scope.presence.is_some() || !held_zone(&presence.zone) {
        return None;
    }
    scope.presence = Some(presence);
    let result = super::delayed::lower(lowering, scope, &without, body);
    Some(result.and_then(|()| {
        if scope.presence.take().is_none() {
            Ok(())
        } else {
            Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("delayed trigger condition on this schedule"),
            ))
        }
    }))
}

fn parse(condition: &ir::Condition) -> Option<Presence> {
    if let ir::Condition::ObjectMatches {
        object:
            ir::ObjectRef::Result {
                result,
                phase: ir::ObjectPhase::After,
                index: 0,
            },
        filter: ir::ObjectFilter::InZone(ir::ZoneScope::Shared(zone)),
    } = condition
    {
        return Some(Presence {
            result: result.0,
            zone: zone.clone(),
        });
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(set),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
    } = condition
    else {
        return None;
    };
    counted(set)
}

/// The three ways to say "those objects that are in this zone".
fn counted(set: &ir::ObjectSet) -> Option<Presence> {
    let (held, zone) = if let ir::ObjectSet::InZone { objects, zone } = set {
        (objects.as_ref(), zone)
    } else if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(zone),
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::InSet(held),
    } = set
    {
        (held.as_ref(), zone)
    } else if let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::InSet(held),
    } = set
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(zone),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } = objects.as_ref()
    {
        (held.as_ref(), zone)
    } else {
        return None;
    };
    let result = if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = held
    {
        result.0
    } else if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    }) = held
    {
        result.0
    } else {
        return None;
    };
    Some(Presence {
        result,
        zone: zone.clone(),
    })
}

/// The condition of the schedule that holds the objects of the result that
/// `holds` names, when one waits for it.
pub(super) fn attach(
    lowering: &mut Lowering,
    scope: &mut Scope,
    holds: impl FnOnce(u32) -> bool,
) -> Lowered<Option<Program>> {
    scope
        .presence
        .take_if(|presence| holds(presence.result))
        .map(|presence| program(lowering, &presence))
        .transpose()
}

/// The condition program: the held set has an object in the zone.
fn program(lowering: &mut Lowering, presence: &Presence) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    let held = scope.emitter.parameter(ValueType::ObjectSet);
    scope
        .transitions_after
        .insert(presence.result, (held, MAXIMUM_BOUNDED_ITEMS));
    let present = ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::InZone {
            objects: Box::new(ir::ObjectSet::Transition {
                result: ir::ResultId(presence.result),
                phase: ir::ObjectPhase::After,
            }),
            zone: presence.zone.clone(),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Greater,
            value: ir::Expr::Constant(0),
        },
    };
    let holds = flow::lower_condition(lowering, &mut scope, &present)?;
    scope.emitter.push(flow::conditional(
        holds,
        false,
        Vec::new(),
        vec![Operation::Fail { code: 1 }],
    ));
    Ok(scope.emitter.finish(ProgramKind::TriggerCondition))
}
