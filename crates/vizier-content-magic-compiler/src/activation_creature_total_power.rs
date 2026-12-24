//! Typed activation condition for the total power of creatures the activator controls.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(crate) fn lower(condition: &ir::Condition) -> Option<crate::ActivationCondition> {
    let ir::Condition::Compare {
        left:
            ir::Expr::Aggregate {
                objects,
                aggregation: ir::Aggregation::Sum,
                property: ir::Property::Power,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(threshold),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let ([
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::ControlledBy(players),
    ]
    | [
        ir::ObjectFilter::ControlledBy(players),
        ir::ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    Some(crate::ActivationCondition {
        value: crate::ActivationConditionValue::ActivatorCreatureTotalPower,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        operand: i64::from(u32::try_from(*threshold).ok()?),
    })
}
