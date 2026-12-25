//! "Each legendary creature you control gets +1/+1 for each other legendary
//! creature you control." When the count describes every affected permanent,
//! each of them is one of the counted objects, and "other" leaves out exactly
//! that one. So one number serves all recipients: the count less one (rule
//! 611.3a). A count that does not describe every recipient is not rewritten.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The change with each count of the other objects written as the count of
/// all of them less one. `None` is a change that has no such count.
pub(super) fn rewrite(affected: &ir::EffectSubjects, change: &ir::Change) -> Option<ir::Change> {
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
        ..
    }) = affected
    else {
        return None;
    };
    let ir::Change::Pump { power, toughness } = change else {
        return None;
    };
    let (new_power, new_toughness) = (less_one(filter, power), less_one(filter, toughness));
    if new_power.is_none() && new_toughness.is_none() {
        return None;
    }
    Some(ir::Change::Pump {
        power: new_power.unwrap_or_else(|| power.clone()),
        toughness: new_toughness.unwrap_or_else(|| toughness.clone()),
    })
}

fn less_one(affected: &ir::ObjectFilter, value: &ir::Expr) -> Option<ir::Expr> {
    let ir::Expr::CountObjects(objects) = value else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: scope @ ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects.as_ref()
    else {
        return None;
    };
    let other = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Affected)))
    };
    let described = parts.iter().filter(|part| !other(part)).cloned();
    let described: Vec<ir::ObjectFilter> = described.collect();
    if described.len() + 1 != parts.len() || !described.iter().all(|part| holds(affected, part)) {
        return None;
    }
    let filter = if let [one] = described.as_slice() {
        one.clone()
    } else {
        ir::ObjectFilter::AllOf(described)
    };
    let all = ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
        scope: scope.clone(),
        kind: kind.clone(),
        filter,
    }));
    Some(ir::Expr::Add(
        Box::new(all),
        Box::new(ir::Expr::Constant(-1)),
    ))
}

/// Whether `part` is one of the printed conditions of `filter`.
fn holds(filter: &ir::ObjectFilter, part: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(members) = filter {
        return members.iter().any(|member| holds(member, part));
    }
    matches!(
        (serde_json::to_value(filter), serde_json::to_value(part)),
        (Ok(filter), Ok(part)) if filter == part
    )
}
