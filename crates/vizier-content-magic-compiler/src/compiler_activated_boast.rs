//! Boast decorates any ordinary activation with attack history and a per-turn limit.
use crate::{ActivationCondition, ActivationConditionValue, ActivationTracking};

pub(crate) fn apply_limit(activation: &mut crate::ActivationSpec) -> Option<()> {
    if activation.tracking != ActivationTracking::None {
        return None;
    }
    activation.conditions.push(ActivationCondition {
        value: ActivationConditionValue::SourceAttackedThisTurn,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    });
    activation.conditions.sort_unstable();
    activation.tracking = ActivationTracking::OnceEachTurn;
    Some(())
}
