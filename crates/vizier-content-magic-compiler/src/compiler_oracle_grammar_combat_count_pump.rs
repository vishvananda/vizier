//! Temporary stat changes evaluated from the current combat participants.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{NumberExpr, compiler_triggers};

use super::{Lowered, target_move};

pub(super) fn lower(
    event: &ir::EventSpec,
    objects: &ir::ObjectSet,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, ObjectSet};
    let EventSpec::Object {
        event,
        objects: ObjectFilter::SameObject(ObjectRef::Source),
    } = event
    else {
        return None;
    };
    let (power_scale, power_count) = scaled_count(power);
    let (toughness_scale, toughness_count) = scaled_count(toughness);
    if matches!(event, ObjectEvent::BecomesBlocked)
        && matches!(objects, ObjectSet::One(ObjectRef::Source))
        && beyond_first_blocker(power_count)
        && beyond_first_blocker(toughness_count)
    {
        return Some(compiler_triggers::blocked_count_pump(
            power_scale,
            toughness_scale,
        ));
    }
    let role = match event {
        ObjectEvent::Attacks => Role::Attacking,
        ObjectEvent::Blocks => Role::Blocking,
        _ => return None,
    };
    let (ir::Expr::CountObjects(power_objects), ir::Expr::CountObjects(toughness_objects)) =
        (power_count, toughness_count)
    else {
        return None;
    };
    let power_filter = participant_filter(power_objects, role)?;
    let toughness_filter = participant_filter(toughness_objects, role)?;
    if power_filter != toughness_filter {
        return None;
    }
    match (objects, role, power_filter) {
        (ObjectSet::One(ObjectRef::Source), Role::Attacking, Participant::Subtype(subtype)) => {
            Some(compiler_triggers::combat_role::source_subtype_count(
                NumberExpr::Constant(power_scale),
                NumberExpr::Constant(toughness_scale),
                subtype.to_owned(),
            ))
        }
        (recipients, _, Participant::Creature)
            if power_scale == 1
                && toughness_scale == 1
                && participant_filter(recipients, role) == Some(Participant::Creature) =>
        {
            Some(compiler_triggers::combat_role::other_participant_count(
                matches!(role, Role::Attacking),
            ))
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Role {
    Attacking,
    Blocking,
}

#[derive(PartialEq, Eq)]
enum Participant {
    Creature,
    Subtype(&'static str),
}

fn scaled_count(expr: &ir::Expr) -> (i64, &ir::Expr) {
    if let ir::Expr::Multiply(left, right) = expr {
        if let ir::Expr::Constant(scale) = left.as_ref() {
            return (*scale, right);
        }
        if let ir::Expr::Constant(scale) = right.as_ref() {
            return (*scale, left);
        }
    }
    (1, expr)
}

fn battlefield_filters(objects: &ir::ObjectSet) -> Option<&[ir::ObjectFilter]> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    Some(filters)
}

fn participant_filter(objects: &ir::ObjectSet, role: Role) -> Option<Participant> {
    use ir::ObjectFilter::{Attacking, Blocking, CardType as Type, Not, SameObject, Subtype};
    let filters = battlefield_filters(objects)?;
    let has_role = |filter: &ir::ObjectFilter| {
        matches!(
            (role, filter),
            (Role::Attacking, Attacking) | (Role::Blocking, Blocking)
        )
    };
    let excludes_source = |filter: &ir::ObjectFilter| matches!(filter, Not(inner) if matches!(inner.as_ref(), SameObject(ir::ObjectRef::Source)));
    if filters.len() != 3 || !filters.iter().any(has_role) || !filters.iter().any(excludes_source) {
        return None;
    }
    match filters
        .iter()
        .find(|filter| !has_role(filter) && !excludes_source(filter))?
    {
        Type(CardType::Creature) => Some(Participant::Creature),
        Subtype(subtype) => Some(Participant::Subtype(target_move::permanent_subtype_label(
            subtype,
        )?)),
        _ => None,
    }
}

fn beyond_first_blocker(expr: &ir::Expr) -> bool {
    use ir::{Expr, ObjectFilter::BlockingObject, ObjectFilter::CardType as Type, ObjectRef};
    let Expr::Maximum(left, right) = expr else {
        return false;
    };
    let ((Expr::Constant(0), subtraction) | (subtraction, Expr::Constant(0))) =
        (left.as_ref(), right.as_ref())
    else {
        return false;
    };
    let Expr::Subtract(count, one) = subtraction else {
        return false;
    };
    let Expr::CountObjects(objects) = count.as_ref() else {
        return false;
    };
    matches!(one.as_ref(), Expr::Constant(1))
        && matches!(
            battlefield_filters(objects),
            Some(
                [Type(CardType::Creature), BlockingObject(ObjectRef::Source)]
                    | [BlockingObject(ObjectRef::Source), Type(CardType::Creature)]
            )
        )
}
