//! Fixed activation limits over the activator's own public objects.

use super::{Lowered, color, target_move::permanent_type};
use crate::{AbilityAst, ActivationCondition, ActivationConditionValue, ActivationObjectCount};
use oracle_ir_grammar::model::{ir, mtg_types::SuperType};
use vizier_rules::IntegerComparison;

pub(super) fn with_condition(
    limits: &ir::ActivationLimits,
    lower: impl FnOnce(&ir::ActivationLimits) -> Option<Lowered>,
) -> Option<Lowered> {
    let Some(condition) = limits.condition.as_ref().and_then(fixed_count) else {
        return lower(limits);
    };
    let mut limits = limits.clone();
    limits.condition = None;
    let (mut ability, syntax, mechanic) = lower(&limits)?;
    let AbilityAst::ActivatedEffects { activation, .. } = &mut ability else {
        return None;
    };
    activation.conditions.push(condition);
    Some((ability, syntax, mechanic))
}

fn fixed_count(condition: &ir::Condition) -> Option<ActivationCondition> {
    let (test, negated) = match condition {
        ir::Condition::Not(test) => (test.as_ref(), true),
        test => (test, false),
    };
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(operand),
            },
    } = test
    else {
        return None;
    };
    let count = selector(objects)?;
    let (comparison, operand) = if negated {
        if *operand != 1 {
            return None;
        }
        (IntegerComparison::Equal, 0)
    } else {
        (IntegerComparison::GreaterThanOrEqual, *operand)
    };
    count
        .accepts_bound(comparison, operand)
        .then_some(ActivationCondition {
            value: ActivationConditionValue::ActivatorObjectCount(count),
            comparison,
            operand,
        })
}

fn selector(objects: &ir::ObjectSet) -> Option<ActivationObjectCount> {
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope};

    let filter = match objects {
        ObjectSet::Zone {
            scope:
                ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
            kind: ObjectKind::Card,
            filter: ObjectFilter::Any,
        } => return Some(ActivationObjectCount::GraveyardCards),
        ObjectSet::Zone {
            scope:
                ZoneScope::Players {
                    zone: EventZone::Battlefield,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                },
            kind: ObjectKind::Permanent,
            filter,
        } => filter,
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: ObjectFilter::AllOf(filters),
        } => match filters.as_slice() {
            [
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                filter,
            ]
            | [
                filter,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ] => filter,
            _ => return None,
        },
        _ => return None,
    };
    match filter {
        ObjectFilter::CardType(kind) => {
            permanent_type(kind).map(ActivationObjectCount::ControlledCardType)
        }
        ObjectFilter::Supertype(SuperType::Snow) => {
            Some(ActivationObjectCount::ControlledSnowPermanents)
        }
        ObjectFilter::Color(printed) => {
            let color = color(printed)?;
            (color != crate::ManaColor::Colorless)
                .then_some(ActivationObjectCount::ControlledColor(color))
        }
        _ => None,
    }
}
