//! Controlled-creature predicates evaluated when an ability is activated.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::IntegerComparison;

use crate::{ActivationCondition, ActivationConditionValue};

/// The catalog's boolean creature gates count creatures controlled by the
/// activator on the battlefield. The caller must bind that player to the
/// ability controller before using the result.
pub(in crate::oracle_node) fn lower(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter as Filter, ObjectKind, ObjectSet};
    let ir::Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Permanent,
        scope,
        filter: Filter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let (controlled_in_scope, shared) = if matches!(
        scope,
        ir::ZoneScope::Players {
            zone: ir::EventZone::Battlefield,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    ) {
        (true, false)
    } else if matches!(scope, ir::ZoneScope::Shared(ir::EventZone::Battlefield)) {
        (false, true)
    } else {
        return None;
    };
    let mut creature = false;
    let mut controlled = controlled_in_scope;
    let mut qualifier = None;
    for filter in filters {
        if matches!(filter, Filter::CardType(CardType::Creature)) && !creature {
            creature = true;
        } else if shared
            && !controlled
            && matches!(
                filter,
                Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        {
            controlled = true;
        } else if qualifier.is_none() {
            if let Filter::Property {
                property: ir::Property::Power,
                test:
                    NumberTest::Compare {
                        comparison: Comparison::GreaterOrEqual,
                        value: Expr::Constant(threshold),
                    },
            } = filter
            {
                qualifier = Some(
                    ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(*threshold),
                );
            } else if matches!(filter, Filter::HasKeyword(ir::Keyword::Flying)) {
                qualifier = Some(ActivationConditionValue::ActivatorControlsCreatureWithFlying);
            } else {
                return None;
            }
        } else {
            return None;
        }
    }
    if !creature || !controlled {
        return None;
    }
    Some(ActivationCondition {
        value: qualifier?,
        comparison: IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    })
}

#[cfg(test)]
#[path = "activation_condition_tests.rs"]
mod tests;
