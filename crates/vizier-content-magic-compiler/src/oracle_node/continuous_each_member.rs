//! A resolving effect on several permanents whose modifier reads each
//! affected permanent itself (rules 608.2h and 611.2c): "double the power of
//! each creature you control". Each member takes its own value, so the
//! values are read inside the iteration that creates its effect.
//!
//! Only values that read each member are admitted; counts over battlefield
//! sets referencing the member are bounded by the member and battlefield sizes.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{IterationAuthority, Operation, ValueType};

use super::{
    AFFECTED, Effect, capture_group, check_effect_source, contribution_duration, create_effect,
    lower_changes, lower_subjects, source_presence,
};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::objects::{self, Objects};

/// Whether the effect is a modifier of a fixed set that reads each member.
pub(super) fn applies(effect: &Effect<'_>) -> bool {
    if !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        || !matches!(effect.affected, ir::EffectSubjects::Objects(set)
            if !matches!(set, ir::ObjectSet::One(..)))
    {
        return false;
    }
    let mut reads_member = false;
    for change in effect.changes {
        match change_reads_member(change) {
            Some(reads) => reads_member |= reads,
            None => return false,
        }
    }
    reads_member
}

fn change_reads_member(change: &ir::Change) -> Option<bool> {
    if let ir::Change::Pump { power, toughness } = change {
        let power = member_value(power)?;
        let toughness = member_value(toughness)?;
        return Some(power || toughness);
    }
    matches!(
        change,
        ir::Change::DoubleStats {
            times: ir::Expr::Constant(1),
            ..
        }
    )
    .then_some(true)
}

/// Whether a value reads the member, or `None` for a value that takes more
/// than one read of it.
fn member_value(value: &ir::Expr) -> Option<bool> {
    if matches!(value, ir::Expr::Constant(_)) {
        return Some(false);
    }
    if matches!(
        value,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Affected,
            property: ir::Property::Power | ir::Property::Toughness | ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    ) {
        return Some(true);
    }
    if let ir::Expr::CountCounters {
        recipients,
        information: ir::Information::CurrentOrLastKnown,
        ..
    } = value
        && reads_affected_counters(recipients)
    {
        return Some(true);
    }
    if let ir::Expr::CountObjects(objects) = value
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        } = objects.as_ref()
    {
        let mut scan = FilterScan::default();
        filter.walk(&mut scan);
        if scan.affected && !scan.nested_count {
            return Some(true);
        }
    }
    if let ir::Expr::Multiply(left, right) | ir::Expr::Add(left, right) = value {
        let (left, right) = (member_value(left)?, member_value(right)?);
        return Some(left || right);
    }
    None
}

#[derive(Default)]
struct FilterScan {
    affected: bool,
    nested_count: bool,
}

impl Visitor for FilterScan {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.affected |= matches!(object, ir::ObjectRef::Affected);
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.nested_count |= matches!(expr, ir::Expr::CountObjects(_));
        !self.nested_count
    }
}

fn reads_affected_counters(recipients: &ir::Recipients) -> bool {
    match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Affected)) => true,
        ir::Recipients::Players(ir::PlayerSet::One(
            ir::PlayerRef::ControllerOf(object) | ir::PlayerRef::OwnerOf(object),
        )) => matches!(object.as_ref(), ir::ObjectRef::Affected),
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Targets(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => false,
    }
}

pub(super) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let source = check_effect_source(lowering, effect);
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    let duration = lowering.field("duration", |lowering| {
        contribution_duration(lowering, effect, scope.resolution)
    });
    let affected = lowering.field("affected", |lowering| {
        lower_subjects(lowering, scope, effect.affected, false)
    });
    let (duration, affected) = (duration?, affected?);
    source?;
    let Objects::Set(set, maximum) = affected else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("value of each affected object"),
        ));
    };
    // The captures of a second effect would need tags of their own.
    if !scope.continuous.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("values of each member beside another effect"),
        ));
    }
    objects::record_affected(scope, &Objects::Set(set, maximum));
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    scope.affected_item = Some(item);
    let changes = lower_changes(lowering, scope, effect.changes, None, false);
    scope.affected_item = None;
    let changes = match changes {
        Ok(changes) => changes,
        Err(refused) => {
            scope.emitter.close_block();
            return Err(refused);
        }
    };
    let group = capture_group(&changes, false, AFFECTED);
    scope.continuous.clone_from(&group.programs);
    scope.continuous_repeatable = false;
    let affected_tag = group.captures[0].tag;
    for spec in group.captures {
        scope.emitter.capture(spec);
    }
    let target = objects::as_target(scope, item);
    scope.emitter.push(Operation::Capture {
        capture_tag: affected_tag,
        value: target,
    });
    for (capture_tag, value) in group.values {
        scope
            .emitter
            .push(Operation::Capture { capture_tag, value });
    }
    create_effect(scope, ability, duration, present);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{change_reads_member, ir};

    #[test]
    fn only_one_doubling_reads_the_member_and_keywords_do_not() {
        for stats in [
            ir::DoubledStats::Power,
            ir::DoubledStats::Toughness,
            ir::DoubledStats::PowerAndToughness,
        ] {
            assert_eq!(
                change_reads_member(&ir::Change::DoubleStats {
                    stats,
                    times: ir::Expr::Constant(1),
                }),
                Some(true)
            );
        }
        assert_eq!(
            change_reads_member(&ir::Change::DoubleStats {
                stats: ir::DoubledStats::Power,
                times: ir::Expr::Constant(2),
            }),
            None
        );
        assert_eq!(
            change_reads_member(&ir::Change::GrantKeyword(ir::Keyword::Trample)),
            None
        );
        assert_eq!(
            change_reads_member(&ir::Change::Pump {
                power: ir::Expr::Constant(1),
                toughness: ir::Expr::Constant(1),
            }),
            Some(false)
        );
    }
}
